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

/// Where the Claude desktop app keeps its local connectors.  Which one depends on how the app was installed.
fn desktop_configs() -> Vec<PathBuf> {
    let name = "claude_desktop_config.json";
    let local = env("LOCALAPPDATA");
    let mut found = vec![env("APPDATA").join("Claude")];
    found.extend(folders(&local.join("Claude-Data")));
    found.extend(
        folders(&local.join("Packages"))
            .into_iter()
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("Claude_"))
            })
            .map(|p| p.join("LocalCache").join("Roaming").join("Claude")),
    );
    found
        .into_iter()
        .filter(|d| d.is_dir())
        .map(|d| d.join(name))
        .collect()
}

/// A real Python: not the Windows Store's placeholder.  The desktop app may not share our PATH, so give it in full.
fn python() -> Option<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .filter(|dir| !dir.to_string_lossy().contains("WindowsApps"))
        .map(|dir| dir.join("python.exe"))
        .find(|p| p.is_file())
}

/// Adds or removes the "spine" connector, leaving everything else in the file as it was.  A file that is not valid
/// JSON is never touched, and the first change keeps a copy beside it.
fn edit_config(file: &Path, entry: Option<&serde_json::Value>) -> bool {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    let Ok(mut config) =
        serde_json::from_str::<serde_json::Value>(if trimmed.is_empty() { "{}" } else { trimmed })
    else {
        return false;
    };
    let Some(root) = config.as_object_mut() else {
        return false;
    };
    match entry {
        Some(entry) => {
            let servers = root
                .entry("mcpServers")
                .or_insert_with(|| serde_json::json!({}));
            let Some(servers) = servers.as_object_mut() else {
                return false;
            };
            servers.insert("spine".into(), entry.clone());
        }
        None => {
            let gone = root
                .get_mut("mcpServers")
                .and_then(|s| s.as_object_mut())
                .and_then(|s| s.remove("spine"));
            if gone.is_none() {
                return true;
            }
        }
    }
    let backup = file.with_extension("json.spine-backup");
    if !text.is_empty() && !backup.exists() && std::fs::write(&backup, &text).is_err() {
        return false;
    }
    serde_json::to_string_pretty(&config).is_ok_and(|new| std::fs::write(file, new).is_ok())
}

/// Ordinary chats in the desktop app, on any plan, can then ask Spine about builds.
fn desktop(app: &Path, remove: bool) -> bool {
    let entry =
        python().map(|p| serde_json::json!({"command": p, "args": [app.join("mcp_server.py")]}));
    if !remove && entry.is_none() {
        return false;
    }
    let mut ok = true;
    for file in desktop_configs() {
        ok &= edit_config(&file, entry.as_ref().filter(|_| !remove));
    }
    ok
}

/// `app` is Spine's install folder.  Returns false when something could not be done.
pub fn connect(app: &Path, remove: bool) -> bool {
    let marker = app.join("connected.txt");
    if remove && !marker.exists() {
        return true; // never connected: remove nothing
    }
    let connected_desktop = desktop(app, remove);
    let skills = env("USERPROFILE").join(".claude").join("skills");
    if !remove && !env("USERPROFILE").join(".claude").is_dir() {
        // No Claude Code here: the desktop connector is all there is to do.
        let _ = std::fs::write(&marker, "Claude desktop");
        return connected_desktop;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_connector_is_added_and_removed_without_touching_the_rest() {
        let dir = std::env::temp_dir().join(format!("spine-config-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let file = dir.join("claude_desktop_config.json");
        let read = || {
            serde_json::from_str::<serde_json::Value>(
                &std::fs::read_to_string(&file).unwrap_or_default(),
            )
        };
        assert!(std::fs::write(
            &file,
            r#"{"preferences":{"a":1},"mcpServers":{"other":{"command":"x"}}}"#
        )
        .is_ok());
        assert!(edit_config(
            &file,
            Some(&serde_json::json!({"command": "python"}))
        ));
        let added = read().unwrap_or_default();
        assert_eq!(added["mcpServers"]["spine"]["command"], "python");
        assert_eq!(added["preferences"]["a"], 1);
        assert!(edit_config(&file, None));
        let removed = read().unwrap_or_default();
        assert!(removed["mcpServers"]["spine"].is_null());
        assert_eq!(removed["mcpServers"]["other"]["command"], "x");
        assert!(std::fs::write(&file, "not json").is_ok());
        assert!(!edit_config(&file, None));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap_or_default(),
            "not json"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
