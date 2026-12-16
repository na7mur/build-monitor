// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.

//! Spine's own window: a small native view of the running monitor, so no browser is needed.

use monitor_core::gdi::{self, Canvas, HANDLE};
use monitor_core::text::span;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

const W: i32 = 440;
const H: i32 = 620;
const BUTTONS: [(&str, f32, f32); 3] = [
    ("Open log", 24.0, 120.0),
    ("All details", 154.0, 130.0),
    ("Stop Spine", 294.0, 122.0),
];

struct State {
    data: PathBuf,
    scale: f32,
    view: Value,
    online: bool,
    said: &'static str,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_mut()
        .map(f)
}

fn port(data: &std::path::Path) -> u16 {
    std::fs::read_to_string(data.join("port"))
        .ok()
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or(8765)
}

/// One request to the monitor on this PC; the body of the answer.
fn ask(port: u16, method: &str, path: &str) -> Option<String> {
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&address, Duration::from_millis(400)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Monitor: 1\r\n\r\n"
    )
    .ok()?;
    let mut answer = String::new();
    s.take(2_000_000).read_to_string(&mut answer).ok()?;
    answer
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
}

fn poll(data: PathBuf) {
    loop {
        let view =
            ask(port(&data), "GET", "/view").and_then(|b| serde_json::from_str::<Value>(&b).ok());
        with_state(|s| {
            s.online = view.is_some();
            if let Some(v) = view {
                s.view = v;
            }
        });
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn short(words: &str, n: usize) -> String {
    if words.chars().count() <= n {
        words.to_string()
    } else {
        format!("{}\u{2026}", words.chars().take(n - 1).collect::<String>())
    }
}

fn draw(c: &Canvas, s: &State) {
    let w = W as f32;
    c.fill(0.0, 0.0, w, H as f32, 0.0, gdi::BG);
    c.text((24.0, 28.0), "Spine", 24.0, gdi::TEXT, true, true);
    c.text((90.0, 31.0), "by nazmur", 13.0, gdi::DIM, false, true);
    // Claude's own job, when it has a to-do list, sits above the build.
    let job = &s.view["jobs"][0];
    let top = if job.is_object() { 108.0 } else { 0.0 };
    if job.is_object() {
        let percent = job["percent"].as_f64().unwrap_or(0.0) as f32;
        let (done, total) = (
            job["done"].as_u64().unwrap_or(0),
            job["total"].as_u64().unwrap_or(0),
        );
        let tone = if done == total { gdi::GREEN } else { gdi::BLUE };
        c.fill(24.0, 56.0, w - 48.0, 96.0, 14.0, gdi::CARD);
        c.text(
            (42.0, 76.0),
            &short(
                &format!("Claude \u{b7} {}", job["title"].as_str().unwrap_or("")),
                40,
            ),
            14.0,
            gdi::TEXT,
            true,
            true,
        );
        let left = job["left"]
            .as_f64()
            .map(|l| format!(" \u{b7} about {} left", span(l)))
            .unwrap_or_default();
        c.text_right(
            (w - 42.0, 76.0),
            &format!("{done} of {total}{left}"),
            13.0,
            gdi::DIM,
        );
        c.fill(42.0, 98.0, w - 130.0, 10.0, 5.0, gdi::TRACK);
        if percent > 0.0 {
            c.fill(
                42.0,
                98.0,
                ((w - 130.0) * percent / 100.0).max(10.0),
                10.0,
                5.0,
                tone,
            );
        }
        c.text_right(
            (w - 42.0, 103.0),
            &format!("{}%", percent.round()),
            13.0,
            gdi::TEXT,
        );
        let now = job["current"]
            .as_str()
            .unwrap_or(if done == total { "All done" } else { "" });
        c.text((42.0, 132.0), &short(now, 54), 13.0, gdi::DIM, false, true);
    }
    let run = &s.view["run"];
    let state = run["state"].as_str().unwrap_or("");
    let (tone, title) = match state {
        _ if !s.online => (gdi::DIM, "Not running"),
        "running" => (gdi::BLUE, "Building"),
        "passed" => (gdi::GREEN, "Passed"),
        "stopped" => (gdi::RED, "Failed"),
        "ended" => (gdi::AMBER, "Ended"),
        _ => (gdi::DIM, "Idle"),
    };
    c.fill(24.0, 56.0 + top, w - 48.0, 128.0, 14.0, gdi::CARD);
    c.outline(24.0, 56.0 + top, w - 48.0, 128.0, 14.0, tone);
    c.fill(42.0, 80.0 + top, 12.0, 12.0, 6.0, tone);
    c.text((64.0, 86.0 + top), title, 26.0, gdi::TEXT, true, true);
    let running = state == "running";
    let step = run["step"].as_str().unwrap_or("");
    let detail = if !s.online {
        "Start Spine from the Start menu.".to_string()
    } else if running {
        format!(
            "{step} \u{b7} {} left",
            span(run["left"].as_f64().unwrap_or(0.0))
        )
    } else if state.is_empty() {
        "This window updates when a build or test starts.".to_string()
    } else {
        let project = run["project"]
            .as_str()
            .map(|p| format!("{p} \u{b7} "))
            .unwrap_or_default();
        format!(
            "{project}took {}",
            span(run["elapsed"].as_f64().unwrap_or(0.0))
        )
    };
    c.text(
        (42.0, 120.0 + top),
        &short(&detail, 52),
        14.0,
        gdi::DIM,
        false,
        true,
    );
    // One bar for the whole run.
    let percent = match state {
        "running" => run["percent"].as_f64().unwrap_or(0.0),
        "passed" => 100.0,
        "" => 0.0,
        _ => {
            let steps = run["steps"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            let done = steps.iter().filter(|x| x["state"] == "done").count();
            100.0 * done as f64 / steps.len().max(1) as f64
        }
    } as f32;
    c.fill(42.0, 148.0 + top, w - 130.0, 10.0, 5.0, gdi::TRACK);
    if percent > 0.0 {
        c.fill(
            42.0,
            148.0 + top,
            ((w - 130.0) * percent / 100.0).max(10.0),
            10.0,
            5.0,
            tone,
        );
    }
    c.text_right(
        (w - 42.0, 153.0 + top),
        &format!("{}%", percent.round()),
        13.0,
        gdi::TEXT,
    );

    let mut y = 212.0 + top;
    if let Some(steps) = run["steps"].as_array() {
        // Instant steps are noise once they are done; the newest twelve rows fit.
        let shown: Vec<&Value> = steps
            .iter()
            .filter(|x| x["state"] != "done" || x["seconds"].as_f64().unwrap_or(0.0) >= 1.0)
            .collect();
        for item in shown
            .iter()
            .skip(shown.len().saturating_sub(if top > 0.0 { 8 } else { 12 }))
        {
            let kind = item["state"].as_str().unwrap_or("");
            let colour = match kind {
                "done" => gdi::GREEN,
                "now" => gdi::BLUE,
                "failed" => gdi::RED,
                _ => gdi::LINE,
            };
            if kind == "done" {
                c.tick_mark(26.0, y, colour);
            } else {
                c.fill(28.0, y - 4.0, 8.0, 8.0, 4.0, colour);
            }
            let ink = if kind == "todo" { gdi::DIM } else { gdi::TEXT };
            c.text(
                (48.0, y),
                &short(item["name"].as_str().unwrap_or(""), 34),
                14.0,
                ink,
                false,
                true,
            );
            if let Some(seconds) = item["seconds"].as_f64() {
                c.text_right((w - 24.0, y), &span(seconds), 13.0, gdi::DIM);
            }
            y += 24.0;
        }
    }
    if state == "stopped" {
        let why = run["diagnosis"]["why"].as_str().unwrap_or("");
        let lines = run["diagnosis"]["lines"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        y += 8.0;
        c.text((24.0, y), &short(why, 58), 14.0, gdi::RED, true, true);
        for line in lines.iter().filter_map(Value::as_str).take(4) {
            y += 20.0;
            if y < 540.0 {
                c.text(
                    (24.0, y),
                    &short(line.trim(), 66),
                    12.0,
                    gdi::DIM,
                    false,
                    true,
                );
            }
        }
    } else if let Some(alert) = s.view["alerts"][0]["text"].as_str() {
        c.text(
            (24.0, y + 8.0),
            &short(alert, 58),
            13.0,
            gdi::AMBER,
            false,
            true,
        );
    }

    for (label, x, width) in BUTTONS {
        c.fill(x, 566.0, width, 34.0, 10.0, gdi::CARD);
        c.outline(x, 566.0, width, 34.0, 10.0, gdi::LINE);
        c.text(
            (x + width / 2.0, 583.0),
            label,
            14.0,
            gdi::TEXT,
            false,
            false,
        );
    }
    if !s.said.is_empty() {
        c.text((w / 2.0, 550.0), s.said, 12.0, gdi::DIM, false, false);
    }
}

fn press(s: &mut State, x: f32, y: f32) {
    if !(566.0..600.0).contains(&y) {
        return;
    }
    let port = port(&s.data);
    match BUTTONS
        .iter()
        .find(|b| x >= b.1 && x <= b.1 + b.2)
        .map(|b| b.0)
    {
        Some("Open log") => {
            let id = s.view["run"]["id"]
                .as_str()
                .unwrap_or("")
                .replace(' ', "%20");
            let opened = ask(port, "POST", &format!("/open/log?run={id}"))
                .is_some_and(|b| b.contains("true"));
            s.said = if opened {
                "Opened in Notepad"
            } else {
                "That log is gone"
            };
        }
        // The full page, only when asked for: it is what costs a browser's memory.
        Some("All details") => {
            let _ = Command::new("explorer.exe")
                .arg(format!("http://127.0.0.1:{port}"))
                .spawn();
            s.said = "Opened in your browser";
        }
        Some("Stop Spine") => {
            let _ = ask(port, "POST", "/quit");
            s.said = "Spine stopped";
        }
        _ => {}
    }
}

unsafe extern "system" fn handle(window: HANDLE, message: u32, wp: usize, lp: isize) -> isize {
    match message {
        0x000F => {
            with_state(|s| gdi::paint(window, W, H, s.scale, |c| draw(c, s)));
        }
        0x0014 => return 1,
        0x0113 => {
            // Twice a second is plenty; the drawing timer is for the installer's animation.
            // SAFETY: our own live window.
            unsafe {
                gdi::SetTimer(window, 1, 500, std::ptr::null());
                gdi::InvalidateRect(window, std::ptr::null(), 0);
            }
        }
        0x0201 => {
            with_state(|s| {
                let (x, y) = (
                    (lp & 0xFFFF) as i16 as f32 / s.scale,
                    ((lp >> 16) & 0xFFFF) as i16 as f32 / s.scale,
                );
                press(s, x, y);
            });
        }
        // SAFETY: ends this thread's message loop.
        0x0002 => unsafe { gdi::PostQuitMessage(0) },
        // SAFETY: the default handling of a message for our window.
        _ => return unsafe { gdi::DefWindowProcW(window, message, wp, lp) },
    }
    0
}

/// Shows the window, or brings the open one forward.
pub fn run(data: PathBuf) {
    if gdi::focus("SpineWindow") {
        return;
    }
    let scale = gdi::start();
    *STATE.lock().unwrap_or_else(|p| p.into_inner()) = Some(State {
        data: data.clone(),
        scale,
        view: Value::Null,
        online: false,
        said: "",
    });
    std::thread::spawn(move || poll(data));
    gdi::run(
        &gdi::Shape {
            class: "SpineWindow",
            title: "Spine",
            width: W,
            height: H,
            bare: false,
        },
        scale,
        handle,
    );
}
