// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
//! Free RAM the gentle way: ask idle programs to give back memory they are not using.  Nothing is closed.
use crate::procs::Watcher;
use monitor_core::win;
use serde_json::{json, Value};
use std::time::Duration;

const NEVER: [&str; 14] = [
    "system",
    "registry",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "smss.exe",
    "dwm.exe",
    "audiodg.exe",
    "memory compression",
    "explorer.exe",
    "claude.exe",
    "spine.exe",
];

/// `keep`: the user's own programs to leave alone (config.json, "keep_running").
fn chosen(keep: &[String]) -> Vec<(u32, String, u64)> {
    let mut watcher = Watcher::new();
    watcher.sample();
    std::thread::sleep(Duration::from_millis(1500));
    let sample = watcher.sample();
    let building: Vec<u32> = sample.tree.iter().map(|p| p.pid).collect();
    let front = watcher.name_of(win::foreground_pid());
    let busy = watcher.busy_names();
    let me = std::process::id();
    let mut list: Vec<(u32, String, u64)> = watcher
        .everything()
        .into_iter()
        .filter(|(pid, name, rss)| {
            let low = name.to_lowercase();
            !building.contains(pid)
                && *pid != me
                && !NEVER.contains(&low.as_str())
                && !keep.contains(&low)
                && low != front
                && !busy.contains(&low)
                && *rss >= 80 * 1_048_576
                && win::Process::trimmable(*pid).is_some()
        })
        .map(|(pid, name, rss)| (pid, name, (rss as f64 / 1_048_576.0).round() as u64))
        .collect();
    list.sort_by_key(|p| std::cmp::Reverse(p.2));
    list
}

pub fn plan(keep: &[String]) -> Value {
    let list = chosen(keep);
    let total: u64 = list.iter().map(|p| p.2).sum();
    json!({"programs": list.iter().map(|(pid, name, mb)| json!({"pid": pid, "name": name, "mb": mb})).collect::<Vec<_>>(),
           "mb": total, "free_mb": win::memory().1})
}

pub fn free(keep: &[String]) -> Value {
    // Plan again right now: something may have started working.
    let list = chosen(keep);
    let before = win::memory().1;
    let done = list
        .iter()
        .filter(|p| win::Process::trimmable(p.0).is_some_and(|h| h.empty_working_set()))
        .count();
    std::thread::sleep(Duration::from_secs(1));
    let after = win::memory().1;
    json!({"trimmed": done, "before_mb": before, "after_mb": after, "freed_mb": after.saturating_sub(before)})
}
