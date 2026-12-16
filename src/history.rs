// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
//! Past step times and test times.
use crate::re;
use crate::text::median;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct History {
    path: PathBuf,
    writable: bool,
    pub stages: BTreeMap<String, Vec<f64>>,
    /// Test names in the order the suite runs them.
    pub names: Vec<String>,
    pub tests: HashMap<String, Vec<f64>>,
    pub overhead: BTreeMap<String, Vec<f64>>,
    pub runs: Vec<String>,
    pub crates: u64,
    /// Step order of the last passed build, per project.
    pub plans: BTreeMap<String, Vec<String>>,
}

fn numbers(v: &Value) -> Vec<f64> {
    match v {
        Value::Array(a) => a.iter().filter_map(Value::as_f64).collect(),
        other => other.as_f64().into_iter().collect(),
    }
}

fn keep_last(list: &mut Vec<f64>, n: usize) {
    let extra = list.len().saturating_sub(n);
    list.drain(..extra);
}

pub fn read_text(path: &Path) -> Option<String> {
    let text = String::from_utf8(std::fs::read(path).ok()?).ok()?;
    Some(
        text.strip_prefix('\u{feff}')
            .map(str::to_string)
            .unwrap_or(text),
    )
}

/// (classname::name, seconds) for every test case in a junit file.
pub fn junit_cases(path: &Path) -> Vec<(String, f64)> {
    let Some(text) = read_text(path) else {
        return vec![];
    };
    let unescape = |s: &str| {
        s.replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    };
    re!(r#"<testcase\s((?:[^>"]|"[^"]*")*)>"#)
        .captures_iter(&text)
        .map(|c| {
            let attrs = &c[1];
            let get = |re: &regex::Regex| {
                re.captures(attrs)
                    .map(|m| unescape(&m[1]))
                    .unwrap_or_default()
            };
            let class = get(re!(r#"\bclassname="([^"]*)""#));
            let name = get(re!(r#"(?:^|\s)name="([^"]*)""#));
            let time = get(re!(r#"\btime="([^"]*)""#)).parse().unwrap_or(0.0);
            (format!("{class}::{name}"), time)
        })
        .collect()
}

impl History {
    pub fn load(path: &Path, writable: bool) -> Self {
        let mut h = History {
            path: path.to_path_buf(),
            writable,
            ..Default::default()
        };
        let Some(data) = read_text(path).and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return h;
        };
        let pairs = |key: &str| -> Vec<(String, Vec<f64>)> {
            data[key]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|e| Some((e["n"].as_str()?.to_string(), numbers(&e["t"]))))
                        .collect()
                })
                .unwrap_or_default()
        };
        for (n, t) in pairs("stages") {
            if n.contains('|') && !t.is_empty() {
                h.stages.insert(n, t);
            }
        }
        for (n, t) in pairs("tests") {
            if h.tests.insert(n.clone(), t).is_none() {
                h.names.push(n);
            }
        }
        if let Some(o) = data["overhead"].as_object() {
            h.overhead = o.iter().map(|(k, v)| (k.clone(), numbers(v))).collect();
        }
        h.runs = data["runs"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        h.crates = data["crates"].as_u64().unwrap_or(0);
        h.plans = serde_json::from_value(data["plans"].clone()).unwrap_or_default();
        h
    }

    pub fn samples(&self, kind: &str, stage: &str) -> Vec<f64> {
        if let Some(own) = self.stages.get(&format!("{kind}|{stage}")) {
            return own.clone();
        }
        let end = format!("|{stage}");
        self.stages
            .iter()
            .filter(|(k, _)| k.ends_with(&end))
            .flat_map(|(_, v)| v.iter().copied())
            .collect()
    }

    pub fn usual(&self, kind: &str, stage: &str) -> Option<f64> {
        median(&self.samples(kind, stage))
    }

    pub fn add(&mut self, kind: &str, stage: &str, seconds: f64) {
        let list = self.stages.entry(format!("{kind}|{stage}")).or_default();
        list.push((seconds * 10.0).round() / 10.0);
        keep_last(list, 10);
    }

    pub fn add_junit(&mut self, path: &Path) {
        let mut names = Vec::new();
        let mut tests = HashMap::new();
        for (key, time) in junit_cases(path) {
            if !tests.contains_key(&key) {
                let mut list = self.tests.get(&key).cloned().unwrap_or_default();
                list.push(time);
                keep_last(&mut list, 10);
                tests.insert(key.clone(), list);
                names.push(key);
            }
        }
        // A hand-picked run of a few tests must not replace the whole suite's order.
        if !names.is_empty() && names.len() * 2 >= self.names.len() {
            self.names = names;
            self.tests = tests;
        }
    }

    pub fn save(&self) {
        if !self.writable {
            return;
        }
        let data = json!({
            "stages": self.stages.iter().map(|(n, t)| json!({"n": n, "t": t})).collect::<Vec<_>>(),
            "tests": self.names.iter().map(|n| json!({"n": n, "t": self.tests.get(n)})).collect::<Vec<_>>(),
            "overhead": self.overhead,
            "runs": self.runs.iter().skip(self.runs.len().saturating_sub(200)).collect::<Vec<_>>(),
            "crates": self.crates,
            "plans": self.plans,
        });
        let tmp = self.path.with_extension("tmp");
        if std::fs::write(&tmp, data.to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }
}
