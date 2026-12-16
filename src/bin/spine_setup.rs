// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.

//! The installer's face: the logo's five bars are the progress bar.  It wraps the real installer (built with Inno
//! Setup and carried inside this file), which it runs quietly.  Without a payload it is the uninstaller.
#![windows_subsystem = "windows"]
// PAYLOAD is empty in the uninstaller build and not in the installer build.
#![allow(clippy::const_is_empty)]

use monitor_core::gdi::{
    self, Canvas, AMBER, BG, BLUE, CARD, DIM, GREEN, HANDLE, LINE, RED, TEXT, TRACK,
};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::Mutex;
use std::time::Instant;

const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));
const W: i32 = 720;
const H: i32 = 460;
const NO_WINDOW: u32 = 0x0800_0000;

const BARS: [(f32, f32, u32); 5] = [
    (60.0, 200.0, BLUE),
    (20.0, 220.0, BLUE),
    (0.0, 210.0, GREEN),
    (30.0, 230.0, AMBER),
    (60.0, 190.0, AMBER),
];
const INSTALLING: [&str; 5] = [
    "Closing the old copy",
    "Copying Spine",
    "Adding shortcuts",
    "Setting up your choices",
    "Starting Spine",
];
const REMOVING: [&str; 5] = [
    "Stopping Spine",
    "Removing shortcuts",
    "Disconnecting Claude Code",
    "Removing files",
    "Tidying up",
];

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Choose,
    Working,
    Done,
    Failed,
}

struct State {
    removing: bool,
    phase: Phase,
    since: Instant,
    born: Instant,
    scale: f32,
    startup: bool,
    desktop: bool,
    claude: bool,
    has_claude: bool,
    wipe: bool,
    fills: [f32; 5],
    reached: usize,
    logo: f32,
    child: Option<Child>,
    exited: Option<Instant>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn local() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
}

fn app() -> PathBuf {
    local().join("Programs").join("Spine")
}

fn work() -> PathBuf {
    std::env::temp_dir().join("spine-setup")
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let part = |shift: u32| {
        let (x, y) = (((a >> shift) & 255) as f32, ((b >> shift) & 255) as f32);
        ((x + (y - x) * t.clamp(0.0, 1.0)) as u32) << shift
    };
    part(16) | part(8) | part(0)
}

/// Writes the carried installer to Temp so it can be run.
fn unpack() -> Option<PathBuf> {
    let folder = work();
    std::fs::create_dir_all(&folder).ok()?;
    let file = folder.join(format!("spine-core-{}.exe", std::process::id()));
    std::fs::write(&file, PAYLOAD).ok()?;
    Some(file)
}

fn start(state: &mut State) {
    let child = if state.removing {
        Command::new(app().join("unins000.exe"))
            .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
            .spawn()
            .ok()
    } else {
        let mut tasks = vec![];
        for (on, name) in [
            (state.startup, "startup"),
            (state.desktop, "desktop"),
            (state.claude && state.has_claude, "claude"),
        ] {
            if on {
                tasks.push(name);
            }
        }
        let _ = std::fs::remove_file(work().join("setup.log"));
        unpack().and_then(|file| {
            Command::new(file)
                .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
                .raw_arg(format!("/TASKS=\"{}\"", tasks.join(",")))
                .raw_arg(format!("/LOG=\"{}\"", work().join("setup.log").display()))
                .spawn()
                .ok()
        })
    };
    state.phase = if child.is_some() {
        Phase::Working
    } else {
        Phase::Failed
    };
    state.child = child;
    state.since = Instant::now();
}

/// How many of the five steps the real work has reached.
fn progress(state: &mut State) -> usize {
    if let Some(Ok(Some(status))) = state.child.as_mut().map(Child::try_wait) {
        if !status.success() {
            state.phase = Phase::Failed;
            return state.reached;
        }
        state.exited.get_or_insert_with(Instant::now);
    }
    if state.removing {
        // The uninstaller hands over to a copy of itself: it is done when its own file has gone.
        if state.exited.is_some() && !app().join("unins000.exe").exists() {
            if state.wipe {
                let _ = std::fs::remove_dir_all(local().join("Spine"));
            }
            return 5;
        }
        if state.since.elapsed().as_secs() > 90 {
            state.phase = Phase::Failed;
        }
        return (state.since.elapsed().as_millis() / 700).min(4) as usize;
    }
    if state.exited.is_some() {
        return 5;
    }
    let log = std::fs::read(work().join("setup.log")).unwrap_or_default();
    let log = String::from_utf8_lossy(&log);
    let marks = [
        "Dest filename:",
        "-- Icon entry --",
        "-- Run entry --",
        "Installation process succeeded",
    ];
    marks
        .iter()
        .rposition(|m| log.contains(m))
        .map_or(0, |i| i + 1)
        .min(4)
}

fn tick(state: &mut State) {
    match state.phase {
        Phase::Working => {
            state.logo = (state.logo - 0.07).max(0.0);
            state.reached = progress(state).max(state.reached);
            // One bar after another, never ahead of the real work (the one in hand creeps forward).
            for i in 0..5 {
                let limit = if i < state.reached {
                    1.0
                } else if i == state.reached {
                    0.85
                } else {
                    0.0
                };
                if state.fills[i] < limit {
                    let speed = if limit >= 1.0 { 0.06 } else { 0.012 };
                    state.fills[i] = (state.fills[i] + speed).min(limit);
                }
                if state.fills[i] < 1.0 {
                    break;
                }
            }
            if state.phase == Phase::Working && state.fills.iter().all(|f| *f >= 1.0) {
                state.phase = Phase::Done;
                state.since = Instant::now();
            }
        }
        Phase::Done => {
            state.logo = (state.logo + 0.05).min(1.0);
            // Removing: the bars drain, the last one first.
            if state.removing && state.logo >= 1.0 {
                for i in (0..5).rev() {
                    if state.fills[i] > 0.0 {
                        state.fills[i] = (state.fills[i] - 0.09).max(0.0);
                        break;
                    }
                }
            }
        }
        _ => {}
    }
}

/// The chips on the first screen: (label, on, x, width).
fn chips(state: &State) -> Vec<(&'static str, bool, f32, f32)> {
    let list: Vec<(&str, bool, f32)> = if state.removing {
        vec![("Also delete my history", state.wipe, 210.0)]
    } else {
        let mut l = vec![
            ("Start at sign-in", state.startup, 150.0),
            ("Desktop shortcut", state.desktop, 156.0),
        ];
        if state.has_claude {
            l.push(("Connect Claude", state.claude, 146.0));
        }
        l
    };
    let total: f32 = list.iter().map(|c| c.2).sum::<f32>() + 12.0 * (list.len() as f32 - 1.0);
    let mut x = (W as f32 - total) / 2.0;
    list.into_iter()
        .map(|(label, on, width)| {
            x += width + 12.0;
            (label, on, x - width - 12.0, width)
        })
        .collect()
}

fn button(state: &State) -> Option<&'static str> {
    match state.phase {
        Phase::Choose => Some(if state.removing { "Remove" } else { "Install" }),
        Phase::Done if state.logo >= 1.0 => Some(if state.removing { "Close" } else { "Launch" }),
        Phase::Failed => Some("Close"),
        _ => None,
    }
}

fn draw(c: &Canvas, state: &State) {
    let w = W as f32;
    c.fill(0.0, 0.0, w, H as f32, 0.0, BG);
    c.outline(1.0, 1.0, w - 3.0, H as f32 - 3.0, 18.0, LINE);
    c.text((w - 26.0, 24.0), "\u{d7}", 22.0, DIM, false, false);
    let t = state.born.elapsed().as_secs_f32();
    let working = if state.removing { REMOVING } else { INSTALLING };
    let pulse = if state.phase == Phase::Done {
        state.since.elapsed().as_secs_f32() - 0.35
    } else {
        -1.0
    };
    for (i, (dx, width, colour)) in BARS.iter().enumerate() {
        let (lx, ly, lw) = (w / 2.0 - 130.0 + dx, 70.0 + i as f32 * 31.0, *width);
        let (px, py, pw) = (150.0, 78.0 + i as f32 * 40.0, 420.0);
        let l = ease(state.logo);
        let (mut x, y, bw) = (px + (lx - px) * l, py + (ly - py) * l, pw + (lw - pw) * l);
        // On opening, the bars slide in from alternate sides.
        x += (1.0 - ease(t * 1.5 - i as f32 * 0.09)) * if i % 2 == 1 { w } else { -w };
        if !state.removing && (0.0..0.6).contains(&pulse) {
            let grow = pulse / 0.6 * 7.0;
            let fade = mix(*colour, BG, pulse / 0.6);
            c.outline(
                x - grow,
                y - grow,
                bw + 2.0 * grow,
                22.0 + 2.0 * grow,
                11.0 + grow,
                fade,
            );
        }
        // The logo is whole on the first screen; after that each bar shows its own step.
        let fill = if state.phase == Phase::Choose {
            1.0
        } else {
            state.fills[i]
        };
        c.fill(x, y, bw, 22.0, 11.0, TRACK);
        if fill > 0.02 {
            c.fill(x, y, (bw * fill).max(22.0), 22.0, 11.0, *colour);
        }
        if state.logo < 0.3 && state.phase == Phase::Working && fill > 0.02 {
            let ink = if fill > 0.55 { BG } else { TEXT };
            let done = fill >= 1.0;
            if done {
                c.tick_mark(x + 14.0, y + 11.0, ink);
            }
            c.text(
                (x + if done { 34.0 } else { 14.0 }, y + 11.0),
                working[i],
                14.0,
                ink,
                true,
                true,
            );
        }
    }
    let (title, under) = match (state.phase, state.removing) {
        (Phase::Choose, false) => ("Spine", "by nazmur"),
        (Phase::Choose, true) => (
            "Remove Spine?",
            "your history is kept unless you say otherwise",
        ),
        (Phase::Working, false) => ("Spine", "installing"),
        (Phase::Working, true) => ("Removing", "Spine"),
        (Phase::Done, false) => ("Spine", "Ready"),
        (Phase::Done, true) => ("Removed", "Thanks for trying Spine"),
        (Phase::Failed, _) => (
            "That did not work",
            "details are in your Temp folder, spine-setup\\setup.log",
        ),
    };
    c.text(
        (w / 2.0, 292.0),
        title,
        40.0,
        if state.phase == Phase::Failed {
            RED
        } else {
            TEXT
        },
        true,
        false,
    );
    c.text((w / 2.0, 325.0), under, 16.0, DIM, false, false);
    if state.phase == Phase::Choose {
        for (label, on, x, width) in chips(state) {
            c.fill(
                x,
                348.0,
                width,
                30.0,
                15.0,
                if on { 0x001A_2846 } else { CARD },
            );
            c.outline(x, 348.0, width, 30.0, 15.0, if on { BLUE } else { LINE });
            if on {
                c.tick_mark(x + 14.0, 363.0, BLUE);
            }
            let words = if on {
                label.to_string()
            } else {
                format!("+ {label}")
            };
            let centre = x + width / 2.0 + if on { 9.0 } else { 0.0 };
            c.text(
                (centre, 363.0),
                &words,
                15.0,
                if on { TEXT } else { DIM },
                false,
                false,
            );
        }
    }
    if state.phase == Phase::Working {
        let step = state.fills.iter().position(|f| *f < 1.0).unwrap_or(4);
        c.text(
            (w / 2.0, 368.0),
            &format!("{}\u{2026}", working[step]),
            16.0,
            DIM,
            false,
            false,
        );
    }
    if let Some(label) = button(state) {
        let colour = if state.removing && state.phase == Phase::Choose {
            RED
        } else {
            BLUE
        };
        c.fill(w / 2.0 - 90.0, 396.0, 180.0, 40.0, 20.0, colour);
        c.text((w / 2.0, 416.0), label, 18.0, 0x00FF_FFFF, true, false);
    }
}

/// The main button was pressed (or Enter).  Returns true when the window should close.
fn act(state: &mut State) -> bool {
    match (state.phase, button(state)) {
        (Phase::Choose, _) => {
            start(state);
            false
        }
        (Phase::Done, Some("Launch")) => {
            let _ = Command::new(app().join("spine.exe")).spawn();
            true
        }
        (Phase::Done | Phase::Failed, Some(_)) => true,
        _ => false,
    }
}

fn click(state: &mut State, x: f32, y: f32) -> bool {
    if x > W as f32 - 48.0 && y < 46.0 {
        // Never walk away from half an install.
        return state.phase != Phase::Working;
    }
    if state.phase == Phase::Choose && (348.0..378.0).contains(&y) {
        let hit = chips(state)
            .into_iter()
            .find(|c| x >= c.2 && x <= c.2 + c.3)
            .map(|c| c.0);
        match hit {
            Some("Start at sign-in") => state.startup = !state.startup,
            Some("Desktop shortcut") => state.desktop = !state.desktop,
            Some("Connect Claude") => state.claude = !state.claude,
            Some(_) => state.wipe = !state.wipe,
            None => {}
        }
        return false;
    }
    if (W as f32 / 2.0 - 90.0..W as f32 / 2.0 + 90.0).contains(&x) && (396.0..436.0).contains(&y) {
        return act(state);
    }
    false
}

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_mut()
        .map(f)
}

unsafe extern "system" fn handle(window: HANDLE, message: u32, wp: usize, lp: isize) -> isize {
    match message {
        0x000F => {
            with_state(|s| gdi::paint(window, W, H, s.scale, |c| draw(c, s)));
        }
        0x0014 => return 1,
        0x0113 => {
            with_state(tick);
            // SAFETY: our own live window.
            unsafe { gdi::InvalidateRect(window, std::ptr::null(), 0) };
        }
        0x0201 => {
            let result = with_state(|s| {
                let (x, y) = (
                    (lp & 0xFFFF) as i16 as f32 / s.scale,
                    ((lp >> 16) & 0xFFFF) as i16 as f32 / s.scale,
                );
                // Anywhere that is not a control drags the window.
                let control = (y > 340.0 && y < 440.0 && x > 90.0 && x < W as f32 - 90.0)
                    || (x > W as f32 - 48.0 && y < 46.0);
                (control, click(s, x, y))
            });
            match result {
                Some((false, _)) => gdi::drag(window),
                Some((_, true)) => gdi::close(window),
                _ => {}
            }
        }
        0x0100 if wp == 13 => {
            if with_state(act) == Some(true) {
                gdi::close(window);
            }
        }
        0x0100 if wp == 27 => {
            if with_state(|s| s.phase != Phase::Working) == Some(true) {
                gdi::close(window);
            }
        }
        // SAFETY: ends this thread's message loop.
        0x0002 => unsafe { gdi::PostQuitMessage(0) },
        // SAFETY: the default handling of a message for our window.
        _ => return unsafe { gdi::DefWindowProcW(window, message, wp, lp) },
    }
    0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Updates and scripts: behave exactly like the installer inside.
    let quiet = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("/VERYSILENT") || a.eq_ignore_ascii_case("/SILENT"));
    if !PAYLOAD.is_empty() && quiet {
        let code = unpack()
            .and_then(|file| Command::new(file).args(&args).status().ok())
            .and_then(|s| s.code())
            .unwrap_or(1);
        std::process::exit(code);
    }
    let removing = PAYLOAD.is_empty();
    // The uninstaller cannot delete itself from inside the folder it empties: run a copy from Temp.
    if removing && !args.iter().any(|a| a == "--copied") {
        let copy = work().join("spine-remove.exe");
        let moved = std::env::current_exe()
            .ok()
            .filter(|_| std::fs::create_dir_all(work()).is_ok())
            .and_then(|me| std::fs::copy(me, &copy).ok());
        if moved.is_some()
            && Command::new(&copy)
                .arg("--copied")
                .creation_flags(NO_WINDOW)
                .spawn()
                .is_ok()
        {
            return;
        }
    }
    let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let scale = gdi::start();
    *STATE.lock().unwrap_or_else(|p| p.into_inner()) = Some(State {
        removing,
        phase: Phase::Choose,
        since: Instant::now(),
        born: Instant::now(),
        scale,
        startup: true,
        desktop: false,
        claude: true,
        has_claude: home.join(".claude").is_dir(),
        wipe: false,
        fills: [0.0; 5],
        reached: 0,
        logo: 1.0,
        child: None,
        exited: None,
    });
    let title = if removing {
        "Remove Spine"
    } else {
        "Spine Setup"
    };
    gdi::run(
        &gdi::Shape {
            class: "SpineSetup",
            title,
            width: W,
            height: H,
            bare: true,
        },
        scale,
        handle,
    );
}
