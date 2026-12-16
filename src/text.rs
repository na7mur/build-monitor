// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
//! Small helpers: cached patterns, hiding the user name, durations and local time.
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

/// A pattern compiled once.  The patterns are fixed text, checked by the tests.
#[macro_export]
macro_rules! re {
    ($pattern:expr) => {{
        static CELL: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        CELL.get_or_init(|| regex::Regex::new($pattern).expect("fixed pattern"))
    }};
}

/// The first `n` characters (not bytes: logs hold ticks and box characters).
pub fn cut(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// Everything after the first `n` characters.
pub fn skip(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or("", |(i, _)| &s[i..])
}

struct Names {
    paths: Vec<Regex>,
    words: Vec<Regex>,
}

fn names() -> &'static Names {
    static NAMES: OnceLock<Names> = OnceLock::new();
    NAMES.get_or_init(|| {
        let profile = std::env::var("USERPROFILE").unwrap_or_default();
        let insensitive = |s: &str| Regex::new(&format!("(?i){}", regex::escape(s))).ok();
        let paths = if profile.is_empty() {
            vec![]
        } else {
            [
                profile.clone(),
                profile.replace('\\', "\\\\"),
                profile.replace('\\', "/"),
            ]
            .iter()
            .filter_map(|p| insensitive(p))
            .collect()
        };
        let folder = profile.rsplit(['\\', '/']).next().unwrap_or("").to_string();
        let mut wanted = vec![std::env::var("USERNAME").unwrap_or_default(), folder];
        wanted.sort();
        wanted.dedup();
        let words = wanted
            .iter()
            .filter(|n| n.chars().count() > 2)
            .filter_map(|n| insensitive(n))
            .collect();
        Names { paths, words }
    })
}

/// Hide the Windows user name and profile folder in anything shown or saved.
pub fn clean_names(text: &str) -> String {
    let mut out = text.to_string();
    for p in &names().paths {
        out = p.replace_all(&out, "%USERPROFILE%").into_owned();
    }
    for word in &names().words {
        let mut next = String::with_capacity(out.len());
        let mut last = 0;
        for m in word.find_iter(&out) {
            let before = out[..m.start()].chars().next_back();
            let after = out[m.end()..].chars().next();
            if before.is_some_and(|c| c.is_ascii_alphanumeric())
                || after.is_some_and(|c| c.is_ascii_alphanumeric())
            {
                continue;
            }
            next.push_str(&out[last..m.start()]);
            next.push_str("<user>");
            last = m.end();
        }
        next.push_str(&out[last..]);
        out = next;
    }
    out
}

pub fn clean(value: Value) -> Value {
    match value {
        Value::String(s) => Value::String(clean_names(&s)),
        Value::Array(a) => Value::Array(a.into_iter().map(clean).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, clean(v))).collect()),
        other => other,
    }
}

/// Rounds halves to even.
pub fn round(v: f64) -> i64 {
    v.round_ties_even() as i64
}

pub fn span(seconds: f64) -> String {
    let s = round(seconds).max(0);
    if s < 90 {
        return format!("{s}s");
    }
    let (m, s) = (s / 60, s % 60);
    if m >= 60 {
        format!("{}h {:02}m", m / 60, m % 60)
    } else {
        format!("{m}m {s:02}s")
    }
}

/// The upper middle value.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut s = values.to_vec();
    s.sort_by(f64::total_cmp);
    s.get(s.len() / 2).copied()
}

pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

pub fn epoch_of(t: std::io::Result<std::time::SystemTime>) -> Option<f64> {
    t.ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs_f64())
}

pub fn stamp_iso(epoch: f64) -> String {
    let (y, mo, d, h, mi, s) = crate::win::local(epoch);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}")
}

/// "2030-01-31 20:13"
pub fn stamp_minute(epoch: f64) -> String {
    let (y, mo, d, h, mi, _) = crate::win::local(epoch);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

/// Reads "2030-01-31T20:13:00" (local time).
pub fn parse_local(text: &str) -> Option<f64> {
    let c = re!(r"^(\d{4})-(\d\d)-(\d\d)[T ](\d\d):(\d\d):(\d\d)").captures(text)?;
    let n = |i: usize| c[i].parse::<u16>().ok();
    crate::win::from_local(n(1)?, n(2)?, n(3)?, n(4)?, n(5)?, n(6)?)
}
