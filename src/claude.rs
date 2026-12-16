// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.

//! Connects Claude Code to Spine (the MCP server, the skills and the status line), or removes them again.  Done here
//! and not by a script, so the installer never has to start a hidden shell.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// (folder under ~/.claude/skills, where it sits beside spine.exe)
const PARTS: [(&str, &str); 3] = [
    ("spine", "skill/spine"),
    ("spine-export", "skill/spine-export"),
    ("spine-indicator", "mod/spine-indicator"),
];

fn env(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).unwrap_or_default())
}

fn folders(at: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(at)
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// Claude Code's program: on PATH, else the newest copy the desktop app keeps for itself.
fn claude() -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .flat_map(|dir| ["claude.exe", "claude.cmd"].map(|n| dir.join(n)))
        .find(|p| p.is_file());
    on_path.or_else(|| {
        let mut found: Vec<PathBuf> = folders(&env("LOCALAPPDATA").join("Claude-Data"))
            .iter()
            .flat_map(|d| folders(&d.join("claude-code")))
            .flat_map(|d| folders(&d))
            .chain(folders(&env("APPDATA").join("Claude").join("claude-code")))
            .map(|d| d.join("claude.exe"))
            .filter(|p| p.is_file())
            .collect();
        found.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        found.pop()
    })
}

fn quiet(program: &Path, args: &[&std::ffi::OsStr]) -> bool {
    Command::new(program)
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for item in std::fs::read_dir(from)? {
        let item = item?;
        let target = to.join(item.file_name());
        if item.file_type()?.is_dir() {
            copy_folder(&item.path(), &target)?;
        } else {
            std::fs::copy(item.path(), target)?;
        }
    }
    Ok(())
}

/// `app` is Spine's install folder.  Returns false when something could not be done.
pub fn connect(app: &Path, remove: bool) -> bool {
    let marker = app.join("connected.txt");
    if remove && !marker.exists() {
        return true; // never connected: remove nothing
    }
    let skills = env("USERPROFILE").join(".claude").join("skills");
    let program = claude();
    if let Some(program) = &program {
        let args = ["mcp", "remove", "--scope", "user", "spine"].map(std::ffi::OsStr::new);
        quiet(program, &args);
    }
    let mut ok = true;
    for (name, source) in PARTS {
        let to = skills.join(name);
        let _ = std::fs::remove_dir_all(&to);
        if !remove {
            ok &= copy_folder(&app.join(source), &to).is_ok();
        }
    }
    if remove {
        let _ = std::fs::remove_file(marker);
        return ok;
    }
    let _ = std::fs::write(&marker, "Claude Code");
    let paths = format!(
        "{}\n{}\n",
        app.display(),
        env("LOCALAPPDATA").join("Spine").display()
    );
    ok &= std::fs::write(skills.join("spine-indicator").join("app.txt"), paths).is_ok();
    let server = app.join("mcp_server.py");
    ok && program.is_some_and(|program| {
        let mut args: Vec<&std::ffi::OsStr> =
            ["mcp", "add", "--scope", "user", "spine", "--", "python"]
                .map(std::ffi::OsStr::new)
                .to_vec();
        args.push(server.as_os_str());
        quiet(&program, &args)
    })
}
