// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
//! One watched log: what step it is on, how long is left, and what went wrong.
use crate::history::{junit_cases, History};
use crate::re;
use crate::text::{self, clean, cut, median, round, skip, span};
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const ERROR: &str = r"FullyQualifiedErrorId|^error(\[E\d+\])?:|^FAILED |^FAIL  |^Traceback |SystemExit|was not found|is missing|^ERROR[: ]|panicked at|^test result: FAILED|^PyInstaller failed|MemoryError|No space left|^Diff in |Windows fatal exception|Fatal Python error";
const NOISE: &str = r"^\s*$|^\d+ INFO:|^\s+\^|^\s*~|CategoryInfo|^\s+\+ \.\.\.|DeprecationWarning|^\s*lt\.|^qt\.|WARNING: Failed to collect submodules|failed during activation|^PASS  |^SKIP  |^Adding imports:";
/// Failures of other tools: npm, TypeScript, .NET and MSVC, gcc, CMake, Gradle, Go, Docker, make, git.
const GENERIC: &str = r"^npm ERR!|^error TS\d+|: (?:fatal )?error (?:TS|CS|C|LNK|MSB)\d+|: error: |^Build FAILED|^FAILURE: Build failed|^BUILD FAILED|^CMake Error|^--- FAIL:|^ERROR \[|^Tests:\s+\d+ failed|^fatal: |^make(?:\[\d+\])?: \*\*\* |^panic: |^Unhandled exception";
const FAILURE: &str = r"^error\[E\d+\]:|^error: (?:could not compile|test failed|aborting)|^npm ERR!|^error TS\d+|: (?:fatal )?error (?:TS|CS|C|LNK|MSB)\d+|^--- FAIL:|^Tests:\s+\d+ failed|^Build FAILED|^FAILURE: Build failed|^BUILD FAILED|^FAIL \[|^Summary \[.*\b[1-9]\d* failed|^make(?:\[\d+\])?: \*\*\* |^CMake Error|^panic: |^Unhandled exception|^\S+:\d+:\d+: (?:fatal )?error: |^error: (?:failed to|linking|linker|subprocess)";
const STOPS: &str = r"FullyQualifiedErrorId";
const SOFT: &str = r"^Traceback |SystemExit|was not found|is missing|^ERROR[: ]|panicked at";

#[cfg(test)]
mod tests {
    use super::*;

    fn fed(lines: &[&str]) -> Run {
        let h = History::default();
        let mut run = Run::new(Path::new("x.log"), Some(1_797_000_000.0));
        for line in lines {
            run.feed(&h, line, false, 1_797_000_001.0);
        }
        run
    }

    #[test]
    fn another_tools_words_do_not_interrupt_a_build_with_steps() {
        let run = fed(&["=== Building ===", "fatal: not a git repository"]);
        assert!(run.pending.iter().all(|p| p.severity == "warning"));
    }

    #[test]
    fn a_wrapped_command_reports_them_at_once() {
        let run = fed(&[
            "[check] run: typecheck",
            "src/a.ts(1,1): error TS2322: wrong",
        ]);
        assert!(run.pending.iter().any(|p| p.severity == "error"));
    }

    #[test]
    fn step_times_follow_the_planned_order() {
        let h = History::default();
        let mut run = Run::new(Path::new("x.log"), Some(1_797_000_000.0));
        run.plan = vec!["compile".into(), "tests".into(), "package".into()];
        run.feed(&h, "[time] compile: 0:12", false, 1_797_000_001.0);
        assert_eq!(run.current_stage_in(&h), "tests");
    }

    #[test]
    fn words_inside_a_wrapped_run_do_not_end_it() {
        let run = fed(&[
            "[check] run: t",
            "[check] receipt",
            "Done: inner",
            "[check] exit 0",
            "FullyQualifiedErrorId",
        ]);
        assert_eq!(run.state, State::Running);
    }

    #[test]
    fn a_log_is_a_pass_only_when_it_ends_clean() {
        assert_eq!(
            fed(&["5 passed in 1.00s"]).verdict_from_log(),
            State::Passed
        );
        assert_eq!(
            fed(&["2 passed, 1 error in 1.00s"]).verdict_from_log(),
            State::Stopped
        );
        assert_eq!(
            fed(&["5 passed in 1.00s", "starting the next thing"]).verdict_from_log(),
            State::Ended
        );
    }

    #[test]
    fn an_error_only_summary_is_never_a_pass() {
        assert_eq!(
            fed(&["==== 1 error in 0.50s ====", "Done: all good"]).state,
            State::Unsure
        );
        assert_eq!(
            fed(&["4 passed in 1.00s", "1 error in 0.50s"]).verdict_from_log(),
            State::Stopped
        );
    }

    #[test]
    fn a_swallowed_compile_error_is_never_a_pass() {
        let run = fed(&["error[E0308]: mismatched types"]);
        assert!(run.saw_failure);
        assert!(!fed(&["Compiling x v1.0.0", "Finished"]).saw_failure);
    }

    #[test]
    fn harmless_error_words_do_not_fail_a_run() {
        for line in [
            "prog: error: the following arguments are required",
            "fatal: not a git repository",
            "error: expected by this test",
            "    + FullyQualifiedErrorId : NativeCommandError",
        ] {
            assert!(!fed(&[line]).saw_failure, "{line}");
        }
        assert_eq!(
            fed(&["error[E0308]: mismatched types", "Done: build finished"]).state,
            State::Unsure
        );
    }

    #[test]
    fn smoke_and_tool_failures_still_count() {
        for line in [
            "FAIL  window opens",
            "make: *** [all] Error 2",
            "panic: boom",
        ] {
            assert!(fed(&[line]).saw_failure, "{line}");
        }
        // Expected words inside a build with steps stay a warning.
        assert!(!fed(&["=== Building ===", "npm ERR! expected"]).saw_failure);
    }

    #[test]
    fn an_unfinished_last_line_is_not_a_clean_end() {
        let mut run = fed(&["5 passed in 1.00s"]);
        assert_eq!(run.verdict_from_log(), State::Passed);
        run.out.partial = b"Traceback".to_vec();
        assert_eq!(run.verdict_from_log(), State::Ended);
    }

    #[test]
    fn done_after_a_failed_test_is_not_a_pass() {
        assert_eq!(
            fed(&["FAILED tests/a.py::t - boom", "Done: all good"]).state,
            State::Unsure
        );
    }

    #[test]
    fn the_wrappers_log_name_alone_promises_a_receipt() {
        let run = Run::new(
            Path::new("check-20261216-010203-0123456789abcdef.log"),
            Some(1.0),
        );
        assert!(run.receipted);
    }

    #[test]
    fn a_utf16_log_reads_as_lines() {
        let path = std::env::temp_dir().join(format!("spine-utf16-{}.log", std::process::id()));
        let bytes: Vec<u8> = "\u{feff}one \u{4e2d}\r\ntwo\r\nhalf"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert!(std::fs::write(&path, bytes).is_ok());
        let mut tail = Tail::new(path.clone());
        assert_eq!(
            tail.read(),
            vec!["one \u{4e2d}".to_string(), "two".to_string()]
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_run_without_steps_still_shows_activity() {
        let run = fed(&[
            "[check] run: search",
            "collected 4 items",
            "tests/a.py::one PASSED [ 25%]",
            "tests/a.py::two FAILED [ 50%]",
        ]);
        assert_eq!(run.counter(), "2 of 4 tests");
        assert_eq!(run.test_percent(), 50);
        assert_eq!(run.last_line, "tests/a.py::two FAILED [ 50%]");
    }

    #[test]
    fn a_done_line_passes_the_run() {
        let run = fed(&["[time] compile: 0:12", "Done: all good"]);
        assert_eq!(run.state, State::Passed);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Running,
    Passed,
    Stopped,
    Ended,
    /// Exit code 0, but something says the tests did not all pass or run.
    Unsure,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Running => "running",
            State::Passed => "passed",
            State::Stopped => "stopped",
            State::Ended => "ended",
            State::Unsure => "unsure",
        }
    }
}

/// Something to put in the incident log.
#[derive(Default, Clone)]
pub struct Problem {
    pub category: String,
    pub severity: String,
    pub reason: String,
    pub next: String,
    pub step: String,
    pub lines: Vec<String>,
    /// Set when an earlier incident of this category turned out harmless.
    pub resolve: Option<String>,
}

/// Reads only what was added, and closes the file again at once so a build can always delete it.
pub struct Tail {
    pub path: PathBuf,
    pub offset: u64,
    partial: Vec<u8>,
    /// The file starts with a UTF-16 mark: Some(true) for big endian.
    wide: Option<bool>,
}

fn decode(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw).replace('\0', "");
    s.trim_start_matches('\u{feff}')
        .trim_end_matches('\r')
        .to_string()
}

impl Tail {
    fn new(path: PathBuf) -> Self {
        Tail {
            path,
            offset: 0,
            partial: Vec::new(),
            wide: None,
        }
    }

    fn read(&mut self) -> Vec<String> {
        let Ok(size) = std::fs::metadata(&self.path).map(|m| m.len()) else {
            return vec![];
        };
        if size < self.offset {
            self.offset = 0;
            self.partial.clear();
        }
        if size == self.offset {
            return vec![];
        }
        let mut data = std::mem::take(&mut self.partial);
        let got = std::fs::File::open(&self.path).and_then(|mut f| {
            f.seek(SeekFrom::Start(self.offset))?;
            f.take(4_000_000).read_to_end(&mut data)
        });
        self.offset += got.unwrap_or(0) as u64;
        if self.offset == data.len() as u64 && data.len() >= 2 {
            self.wide = match data[..2] {
                [0xFF, 0xFE] => Some(false),
                [0xFE, 0xFF] => Some(true),
                _ => None,
            };
        }
        let Some(big) = self.wide else {
            let mut lines: Vec<&[u8]> = data.split(|&b| b == b'\n').collect();
            self.partial = lines.pop().unwrap_or_default().to_vec();
            // A "line" with no end in sight (a binary file, a runaway progress bar) must not grow for ever.
            if self.partial.len() > 1_000_000 {
                self.partial.clear();
            }
            return lines.into_iter().map(decode).collect();
        };
        // Two bytes to a unit: split after the last whole line break and keep the rest for next time.
        let unit = |p: &[u8]| {
            if big {
                u16::from_be_bytes([p[0], p[1]])
            } else {
                u16::from_le_bytes([p[0], p[1]])
            }
        };
        let end = data
            .chunks_exact(2)
            .rposition(|p| unit(p) == 10)
            .map_or(0, |i| (i + 1) * 2);
        self.partial = data.split_off(end);
        if self.partial.len() > 1_000_000 {
            self.partial.truncate(self.partial.len() % 2);
        }
        let units: Vec<u16> = data.chunks_exact(2).map(unit).collect();
        let text = String::from_utf16_lossy(&units);
        text.split_terminator('\n')
            .map(|l| {
                l.trim_start_matches('\u{feff}')
                    .trim_end_matches('\r')
                    .to_string()
            })
            .collect()
    }

    /// The unfinished last line, when the writer has said it is done.
    fn rest(&mut self) -> Option<String> {
        let left = std::mem::take(&mut self.partial);
        (!left.is_empty() && self.wide.is_none()).then(|| decode(&left))
    }
}

#[derive(Default)]
pub struct Outlook {
    pub current: String,
    pub in_stage: f64,
    pub left: f64,
    pub low: f64,
    pub high: f64,
    pub unknown: Vec<String>,
    pub over: String,
    pub usual: Option<f64>,
}

pub struct Run {
    pub path: PathBuf,
    pub out: Tail,
    err: Tail,
    pub created: f64,
    pub id: String,
    pub kind: &'static str,
    pub backlog: bool,
    /// Finished step times, in the order they were printed.
    pub times: Vec<(String, f64)>,
    stage_start: Option<f64>,
    pub state: State,
    pub ended: Option<f64>,
    pub last_output: f64,
    pub done: usize,
    pub bad: usize,
    pub partial_done: usize,
    partial_bad: usize,
    percent: u32,
    failed_tests: Vec<String>,
    guessed: Vec<String>,
    pub crates: u64,
    pub crate_name: String,
    phase: usize,
    phase_name: &'static str,
    smoke: usize,
    /// A junit file the project writes, from its profile: names and times of its tests.
    pub junit_file: Option<PathBuf>,
    /// The steps a build goes through, from the project's profile.
    pub plan: Vec<String>,
    errors: Vec<String>,
    warnings: Vec<String>,
    context: Vec<String>,
    after: i32,
    recent: [VecDeque<String>; 2],
    after_stream: bool,
    pub summary: Vec<String>,
    skipped: Vec<String>,
    pub cpu: Vec<u32>,
    warned: usize,
    pub is_build: bool,
    pub pending: Vec<Problem>,
    final_said: (String, String),
    asserts: Vec<String>,
    /// Found already old: log it without popping up.
    pub quiet: bool,
    /// Ended only because the log went quiet, not by a receipt or a last line: more output reopens it.
    pub gave_up: bool,
    /// The last read reopened it.  Taken by the monitor.
    pub reopened: bool,
    /// It has been reopened before, so a short silence no longer ends it.
    pub woke: bool,
    /// The name of a command run through check.py: its own past times give the estimate.
    pub task: Option<String>,
    /// The Claude session that started it, when check.py was told.
    pub session: String,
    /// What to call it in plain words, from check.py: "Spine \u{b7} Build", not the command.
    pub title: Option<String>,
    pub project: Option<String>,
    /// A project's own error patterns (profiles.json).
    pub extra: Vec<regex::Regex>,
    /// The newest thing the run wrote, for a run whose steps say little.
    last_line: String,
    /// How many tests the runner said it would run.
    expected: usize,
    /// The wrapper promised to write `<log>.done` when the command really ends.
    pub receipted: bool,
    /// The wrapper's process, so a killed one does not stay "running" for ever.
    pub wrapper: u32,
    /// A compile error, a failed test or another tool's failure was seen in the output.
    saw_failure: bool,
    /// Why a pass is not proven.
    doubt: String,
}

impl Run {
    pub fn new(path: &Path, created: Option<f64>) -> Run {
        // Windows separators, however the path was written down.
        let path = PathBuf::from(path.to_string_lossy().replace('/', "\\"));
        let path = path.as_path();
        let created = created
            .or_else(|| {
                std::fs::metadata(path)
                    .ok()
                    .and_then(|m| text::epoch_of(m.created()))
            })
            .unwrap_or_else(text::now);
        let (_, mo, d, h, mi, s) = crate::win::local(created);
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        Run {
            path: path.to_path_buf(),
            out: Tail::new(path.to_path_buf()),
            err: Tail::new(path.with_extension("err")),
            created,
            id: format!("{mo:02}{d:02}-{h:02}{mi:02}{s:02}-{stem}"),
            kind: "build",
            backlog: true,
            times: vec![],
            stage_start: None,
            state: State::Running,
            ended: None,
            last_output: created,
            done: 0,
            bad: 0,
            partial_done: 0,
            partial_bad: 0,
            percent: 0,
            failed_tests: vec![],
            guessed: vec![],
            crates: 0,
            crate_name: String::new(),
            phase: 0,
            phase_name: "",
            smoke: 0,
            junit_file: None,
            plan: vec![],
            errors: vec![],
            warnings: vec![],
            context: vec![],
            after: 0,
            recent: [VecDeque::new(), VecDeque::new()],
            after_stream: false,
            summary: vec![],
            skipped: vec![],
            cpu: vec![],
            warned: 0,
            is_build: false,
            pending: vec![],
            final_said: (String::new(), String::new()),
            asserts: vec![],
            quiet: false,
            gave_up: false,
            session: String::new(),
            reopened: false,
            woke: false,
            task: None,
            title: None,
            project: None,
            extra: vec![],
            last_line: String::new(),
            expected: 0,
            // The wrapper's own log names promise a receipt, even to a monitor that starts watching late.
            receipted: re!(r"^check-\d{8}-\d{6}-[0-9a-f]{16}$").is_match(&stem),
            wrapper: 0,
            saw_failure: false,
            doubt: String::new(),
        }
    }

    pub fn time(&self, name: &str) -> Option<f64> {
        self.times.iter().find(|(n, _)| n == name).map(|(_, t)| *t)
    }

    fn set_time(&mut self, name: &str, value: f64) {
        match self.times.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = value,
            None => self.times.push((name.to_string(), value)),
        }
    }

    pub fn read(&mut self, h: &History, now: f64) -> bool {
        let before = (self.out.offset, self.err.offset);
        let err = self.err.read();
        let out = self.out.read();
        // More output after the monitor gave up on it: it never ended.  Set before the lines are fed, so that a
        // last line among them still ends it.
        // A log that shrank was started over: that is not the old run speaking.
        if self.out.offset < before.0 || self.err.offset < before.1 {
            self.gave_up = false;
        }
        let grew = self.out.offset > before.0 || self.err.offset > before.1;
        // Any growth is the run speaking, a progress line with no end of line included.
        if grew && !self.backlog {
            self.last_output = now;
        }
        if self.gave_up && grew {
            self.gave_up = false;
            self.reopened = true;
            self.woke = true;
            self.quiet = false;
            self.state = State::Running;
            self.ended = None;
        }
        let stamp = [&self.out.path, &self.err.path]
            .iter()
            .filter_map(|p| {
                std::fs::metadata(p)
                    .ok()
                    .and_then(|m| text::epoch_of(m.modified()))
            })
            .fold(0.0, f64::max);
        let stamp = if stamp > 0.0 { stamp } else { now };
        if self.backlog {
            self.last_output = stamp;
        }
        // Output first: its [time] lines reset the step, and PyInstaller's progress (on the error stream) must survive.
        for line in &out {
            self.feed(h, line, false, now);
        }
        for line in &err {
            self.feed(h, line, true, now);
        }
        let partial_changed = self.read_partial(h);
        let any = !out.is_empty() || !err.is_empty();
        if any || partial_changed {
            self.last_output = stamp;
        }
        if self.receipted && self.state == State::Running && self.settle(h, now) {
            self.backlog = false;
            return true;
        }
        self.backlog = false;
        if any && self.state == State::Stopped {
            let (why, next) = self.diagnose();
            let said = (why.clone(), self.failed_step());
            if said != self.final_said {
                self.final_said = said;
                let lines = self.key_lines();
                self.problem("stopped", "error", &why, &next, lines);
            }
        }
        any || partial_changed
    }

    /// Ends a wrapped run once its receipt is there and both streams have been read to the sizes it names.
    fn settle(&mut self, h: &History, now: f64) -> bool {
        let done: Value = std::fs::read(self.path.with_extension("done"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let (Some(code), Some(out), Some(err)) = (
            done["exit"].as_i64(),
            done["out"].as_u64(),
            done["err"].as_u64(),
        ) else {
            return false;
        };
        if self.out.offset < out || self.err.offset < err {
            return false;
        }
        if let Some(line) = self.out.rest() {
            self.feed(h, &line, false, now);
        }
        if let Some(line) = self.err.rest() {
            self.feed(h, &line, true, now);
        }
        let took = done["ms"].as_u64().map_or(0.0, |ms| ms as f64 / 1000.0);
        if let Some(task) = self.task.clone() {
            self.set_time(&task, took);
        }
        self.doubt = cut(done["doubt"].as_str().unwrap_or(""), 200).to_string();
        if code == 0 && self.doubt.is_empty() && self.reports_failure() {
            self.doubt =
                "The output shows a failure, but the command still reported success.".into();
        }
        self.state = match code {
            0 if self.doubt.is_empty() => State::Passed,
            0 => State::Unsure,
            _ => State::Stopped,
        };
        self.ended = Some(self.created + took);
        if self.state != State::Passed {
            let (why, next) = self.diagnose();
            let lines = self.key_lines();
            self.problem("stopped", "error", &why, &next, lines);
        }
        true
    }

    /// pytest -q leaves its dots on an open line, so an F shows there long before the line ends.
    fn read_partial(&mut self, h: &History) -> bool {
        let text = decode(&self.out.partial);
        let text = if re!(r"^[.FsxXE]+$").is_match(&text) {
            text
        } else {
            String::new()
        };
        let changed = text.len() != self.partial_done;
        self.partial_done = text.len();
        let marks: Vec<usize> = text.match_indices(['F', 'E']).map(|(i, _)| i).collect();
        for at in marks.iter().skip(self.partial_bad) {
            self.test_failed(h, self.done + at);
        }
        self.partial_bad = marks.len();
        changed
    }

    fn test_failed(&mut self, h: &History, index: usize) {
        // A position only names a test inside the full suite, not in a hand-picked run.
        let name = if self.is_build {
            h.names.get(index).cloned()
        } else {
            None
        };
        let lines = name.iter().map(|n| format!("Probably: {n}")).collect();
        if let Some(n) = name {
            self.guessed.push(n);
        }
        self.problem(
            "tests",
            "error",
            "A test failed.",
            "Wait for the end of the run for the exact name.",
            lines,
        );
    }

    fn own_pattern(&self, line: &str) -> bool {
        self.extra.iter().any(|p| p.is_match(line))
    }

    /// Another tool's error words inside a build that prints step times (a test may print them on purpose): only a warning
    /// unless the build then stops.
    fn merely_possible(&self, line: &str) -> bool {
        self.is_build
            && self.task.is_none()
            && !self.own_pattern(line)
            && re!(GENERIC).is_match(line)
            && !re!(ERROR).is_match(line)
    }

    /// Remembers the newest line, and counts tests where the runner prints one per line.
    fn activity(&mut self, line: &str) {
        let text = line.trim();
        if text.is_empty() || text.starts_with("[check]") {
            return;
        }
        self.last_line = cut(text, 200).to_string();
        if let Some(c) = re!(r"^(?:collecting[ .]*)?collected (\d+) items?").captures(text) {
            self.expected = c[1].parse().unwrap_or(0);
        }
        // pytest -v ("file::test PASSED [ 12%]") and cargo test ("test name ... ok").
        let one = re!(r"::.*\s(PASSED|FAILED|SKIPPED|ERROR|XFAIL|XPASS)(?:\s+\[\s*(\d+)%\])?$")
            .captures(text)
            .or_else(|| re!(r"^test .+ \.\.\. (ok|FAILED|ignored)()").captures(text));
        if let Some(c) = one {
            self.done += 1;
            if matches!(&c[1], "FAILED" | "ERROR") {
                self.bad += 1;
            }
            if let Some(p) = c.get(2).and_then(|p| p.as_str().parse().ok()) {
                self.percent = p;
            }
        }
    }

    /// A counter worth showing while there is no time estimate: "42 of 130 tests", "17 crates compiled".
    fn counter(&self) -> String {
        let done = self.done + self.partial_done;
        if done > 0 && self.expected > 0 {
            format!("{done} of {} tests", self.expected)
        } else if done > 0 {
            format!("{done} tests run")
        } else if self.crates > 0 {
            format!("{} crates, now {}", self.crates, self.crate_name)
        } else {
            String::new()
        }
    }

    /// How far the tests are, from the runner's own figures; 0 when it gives none.
    fn test_percent(&self) -> u32 {
        if self.percent > 0 {
            self.percent
        } else if self.expected > 0 {
            (100 * (self.done + self.partial_done).min(self.expected) / self.expected) as u32
        } else {
            0
        }
    }

    pub fn feed(&mut self, h: &History, line: &str, is_error: bool, now: f64) {
        if line == "[check] receipt" && !is_error {
            self.receipted = true;
            return;
        }
        if let Some(pid) = line.strip_prefix("[check] pid ") {
            if self.wrapper == 0 {
                self.wrapper = pid.trim().parse().unwrap_or(0);
            }
            return;
        }
        // Only words no passing run prints.  PowerShell 5.1 wraps any stderr line in a NativeCommandError.
        // Another tool's words in a build with steps may be a test printing them on purpose.
        self.saw_failure |= (re!(FAILURE).is_match(line) && !self.merely_possible(line))
            || line.starts_with("FAIL  ")
            || self.own_pattern(line)
            || (line.contains("FullyQualifiedErrorId") && !line.contains("NativeCommandError"));
        if let Some(id) = line.strip_prefix("[check] session ") {
            if self.session.is_empty() {
                self.session = cut(id.trim(), 80).to_string();
            }
            return;
        }
        if let Some(words) = line.strip_prefix("[check] title ") {
            self.title = Some(cut(words.trim(), 60).to_string());
            return;
        }
        self.activity(line);
        if let Some(name) = line.strip_prefix("[check] run: ") {
            self.task = Some(cut(name.trim(), 60).replace('|', "/"));
            self.kind = "task";
            self.stage_start = (!self.backlog).then_some(now);
            return;
        }
        let dots = if is_error {
            None
        } else {
            re!(r"^([.FsxXE]+)(?:\s+\[\s*(\d+)%\])?\s*$").captures(line)
        };
        if let Some(d) = dots.filter(|d| d[1].len() > 3 || d.get(2).is_some()) {
            if self.time("tests").is_none() {
                let chunk = &d[1];
                let marks: Vec<usize> = chunk.match_indices(['F', 'E']).map(|(i, _)| i).collect();
                for (i, at) in marks.iter().enumerate() {
                    if i >= self.partial_bad {
                        self.test_failed(h, self.done + at);
                    }
                }
                self.done += chunk.len();
                self.bad += marks.len();
                if let Some(p) = d.get(2) {
                    self.percent = p.as_str().parse().unwrap_or(0);
                }
            }
            self.partial_bad = 0;
            self.partial_done = 0;
            return;
        }
        if re!(r"^\d+ INFO: ").is_match(line) {
            let phases: [(&regex::Regex, &'static str); 5] = [
                (
                    re!("Running Analysis|checking Analysis"),
                    "analysing imports",
                ),
                (re!("Building PYZ"), "packing Python code"),
                (re!("Building PKG"), "packing files"),
                (re!("Building EXE"), "making the .exe"),
                (re!("Building COLLECT"), "collecting the app folder"),
            ];
            for (i, (pattern, name)) in phases.iter().enumerate() {
                if i >= self.phase && pattern.is_match(line) {
                    self.phase = i + 1;
                    self.phase_name = name;
                }
            }
            return;
        }
        if let Some(m) = re!(r"^\s*(?:Compiling|Checking) (\S+) (v\S+)").captures(line) {
            self.crates += 1;
            self.crate_name = format!("{} {}", &m[1], &m[2]);
            return;
        }
        if let Some(m) = re!(r"^\[time\] (.+?): (\d+):(\d+)").captures(line) {
            self.is_build = true;
            let seconds =
                m[2].parse::<f64>().unwrap_or(0.0) * 60.0 + m[3].parse::<f64>().unwrap_or(0.0);
            self.set_time(&m[1], seconds);
            self.crate_name.clear();
            self.phase = 0;
            self.phase_name = "";
            self.smoke = 0;
            self.stage_start = (!self.backlog).then_some(now);
            return;
        }
        if re!(r"^=== .+ ===").is_match(line) {
            self.is_build = true;
        }
        if re!(r"^(?:PASS|FAIL)  ").is_match(line) {
            self.smoke += 1;
        }
        if re!(r"\d+ (passed|failed)\b.* in [\d.]+s|^(?:=+ )?(?:\d+ [a-z]+, )*\d+ errors?(?:, \d+ [a-z]+)* in [\d.]+s|^test result: ").is_match(line) {
            if self.summary.len() >= 50 {
                self.summary.remove(0);
            }
            self.summary.push(line.trim_matches(['=', ' ']).to_string());
        }
        if let Some(m) = re!(r"^SKIPPED \[\d+\] (.+)").captures(line) {
            if self.skipped.len() < 40 {
                self.skipped.push(cut(&m[1], 200).to_string());
            }
        }
        if line.starts_with("FAILED ") && self.failed_tests.len() < 500 {
            self.failed_tests.push(skip(line, 7).to_string());
        }
        if line.starts_with("E  ") && self.asserts.len() < 20 {
            self.asserts.push(cut(line, 300).to_string());
        }
        if line.starts_with("Done: ") {
            self.finish(State::Passed, now);
        }
        // Written by check.py when its command ends.
        if let Some(m) = re!(r"^\[check\] exit (-?\d+)").captures(line) {
            if let Some(task) = self.task.clone() {
                let ended = if self.backlog { self.last_output } else { now };
                self.set_time(&task, (ended - self.created).max(0.0));
            }
            if &m[1] == "0" {
                self.finish(State::Passed, now);
            } else {
                self.finish(State::Stopped, now);
                let (why, next) = self.diagnose();
                let lines = self.key_lines();
                self.problem("stopped", "error", &why, &next, lines);
            }
        }
        if line.contains("Warning") || line.contains("WARNING") {
            self.warned += 1;
            if self.warnings.len() < 100 {
                self.warnings.push(cut(line, 200).to_string());
            }
        }

        if re!(NOISE).is_match(line) {
            return;
        }
        let stream = usize::from(is_error);
        let kept = cut(line, 300).to_string();
        if re!(ERROR).is_match(line) || re!(GENERIC).is_match(line) || self.own_pattern(line) {
            if self.errors.len() < 60 {
                self.errors.push(kept.clone());
            }
            if self.context.is_empty()
                || (self.after <= 0
                    && !re!(SOFT).is_match(line)
                    && !self.merely_possible(line)
                    && self.context.len() < 40)
            {
                if self.context.is_empty() {
                    self.context = self.recent[stream].iter().cloned().collect();
                }
                self.context.push(kept.clone());
                self.after = 8;
                self.after_stream = is_error;
            } else if is_error == self.after_stream {
                self.context.push(kept.clone());
                self.after -= 1;
            }
            self.report(line, now);
        } else if self.after > 0 && is_error == self.after_stream {
            self.context.push(kept.clone());
            self.after -= 1;
        }
        self.recent[stream].push_back(kept);
        while self.recent[stream].len() > 7 {
            self.recent[stream].pop_front();
        }
    }

    fn finish(&mut self, state: State, now: f64) {
        // A "Done:" or a stop word printed inside a wrapped run is just output: the receipt decides.
        if self.state == State::Running && !self.receipted {
            self.state = state;
            if state == State::Passed && self.reports_failure() {
                self.state = State::Unsure;
                self.doubt = "The log says done, but tests failed in it.".into();
            }
            self.ended = Some(if self.backlog { self.last_output } else { now });
        }
    }

    fn report(&mut self, line: &str, now: f64) {
        if re!(STOPS).is_match(line) && !line.contains("NativeCommandError") {
            self.finish(State::Stopped, now);
            let (why, next) = self.diagnose();
            let lines = self.key_lines();
            self.problem("stopped", "error", &why, &next, lines);
            return;
        }
        if re!(r"^error(\[E\d+\])?:").is_match(line) {
            let (why, next) = self.diagnose();
            let lines = self.key_lines();
            self.problem("compile", "error", &why, &next, lines);
        } else if line.starts_with("FAILED ") || line.starts_with("test result: FAILED") {
            let reason = if line.starts_with("FAILED") {
                format!("Test failed: {}", skip(cut(line, 200), 7))
            } else {
                "Rust tests failed.".to_string()
            };
            let lines = vec![cut(line, 300).to_string()];
            self.problem(
                "tests",
                "error",
                &reason,
                "Run the failed test alone 3 times: if it passes, the PC was busy.",
                lines,
            );
        } else if line.starts_with("FAIL  ") {
            let reason = format!("Smoke test check failed: {}", skip(line, 6));
            let lines = self.key_lines();
            self.problem(
                "smoke",
                "error",
                &reason,
                "Open the lines below; the built app does not work there.",
                lines,
            );
        } else if self.merely_possible(line) {
            let reason = format!("Possible problem: {}", cut(line, 160));
            let lines = self.key_lines();
            self.problem(
                "warning",
                "warning",
                &reason,
                "Nothing to do unless the build stops.",
                lines,
            );
        } else if re!(GENERIC).is_match(line) || self.own_pattern(line) {
            let reason = format!("Error: {}", cut(line.trim(), 160));
            let lines = self.key_lines();
            self.problem(
                "compile",
                "error",
                &reason,
                "Read the lines shown, or press Copy and paste them to Claude.",
                lines,
            );
        } else if re!(SOFT).is_match(line) || line.starts_with("Diff in ") {
            let reason = format!("Possible problem: {}", cut(line, 160));
            let lines = self.key_lines();
            self.problem(
                "warning",
                "warning",
                &reason,
                "Nothing to do unless the build stops.",
                lines,
            );
        }
    }

    fn problem(
        &mut self,
        category: &str,
        severity: &str,
        reason: &str,
        next: &str,
        mut lines: Vec<String>,
    ) {
        let step = if self.state == State::Stopped {
            self.failed_step()
        } else {
            self.current_stage()
        };
        lines.truncate(15);
        if self.pending.len() < 200 {
            self.pending.push(Problem {
                category: category.into(),
                severity: severity.into(),
                reason: reason.into(),
                next: next.into(),
                step,
                lines,
                resolve: None,
            });
        }
    }

    /// For a log nobody wraps: a pass only when its own last words are a clean test result.
    pub fn verdict_from_log(&self) -> State {
        let bad = self.reports_failure();
        // A line still being written may be the start of anything, so it is never a clean end.
        let clean_end = self.out.partial.is_empty()
            && self.err.partial.is_empty()
            && self.summary.last().is_some_and(|s| {
                re!(r"\b[1-9]\d* passed\b").is_match(s)
                    && self.last_line.trim_matches(['=', ' ']) == s.as_str()
            });
        match (bad, clean_end) {
            (true, _) => State::Stopped,
            (_, true) => State::Passed,
            _ => State::Ended,
        }
    }

    /// A failed test, another tool's failure, or a result line that counts failures or errors.
    fn reports_failure(&self) -> bool {
        self.saw_failure
            || self.tests_failed() > 0
            || self
                .summary
                .iter()
                .any(|s| re!(r"\b[1-9]\d* (failed|errors?)\b|FAILED").is_match(s))
    }

    pub fn key_lines(&self) -> Vec<String> {
        let table = re!(r"^Where the time went|^  [A-Za-z][\w ]+\s+(\d\d:)?\d\d:\d\d\s*$");
        let kept: Vec<&String> = self.context.iter().filter(|x| !table.is_match(x)).collect();
        let first = kept
            .iter()
            .position(|x| re!(ERROR).is_match(x))
            .unwrap_or(0);
        let mut all: Vec<String> = self
            .failed_tests
            .iter()
            .take(4)
            .map(|t| format!("FAILED {t}"))
            .collect();
        all.extend(self.asserts.iter().take(6).cloned());
        all.extend(kept.into_iter().skip(first.saturating_sub(2)).cloned());
        all.iter()
            .take(15)
            .map(|x| cut(x, 220).to_string())
            .collect()
    }

    pub fn recent_lines(&self) -> Vec<String> {
        self.recent[0]
            .iter()
            .chain(self.recent[1].iter())
            .cloned()
            .collect()
    }

    /// Which step broke.  A build prints a step's [time] line even when the step failed.
    pub fn failed_step(&self) -> String {
        if let Some(task) = &self.task {
            return task.clone();
        }
        if !self.failed_tests.is_empty() || self.bad > 0 {
            return "tests".into();
        }
        self.times
            .last()
            .map(|(n, _)| n.clone())
            .unwrap_or_else(|| self.current_stage())
    }

    pub fn diagnose(&self) -> (String, String) {
        if !self.doubt.is_empty() {
            return (
                self.doubt.clone(),
                "Do not count this as a pass: run the whole check and read its result.".into(),
            );
        }
        let everything = self
            .errors
            .iter()
            .chain(self.context.iter())
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        let has = |s: &str| everything.contains(s);
        let group = |re: &regex::Regex, i: usize| {
            re.captures(&everything)
                .and_then(|c| c.get(i))
                .map(|m| m.as_str().to_string())
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        let tests_bad = !self.failed_tests.is_empty() || self.bad > 0;
        if let Some(what) = group(re!(r"(?m)^error(\[E\d+\])?: (.+)"), 2) {
            let at = group(re!(r"--> (\S+:\d+)"), 1)
                .map(|w| format!(" ({w})"))
                .unwrap_or_default();
            return (
                format!("Rust did not compile: {what}{at}"),
                "Fix that file and build again.".into(),
            );
        }
        if tests_bad {
            let count = self.failed_tests.len().max(self.bad);
            let mut reason = if count > 0 {
                format!("{count} test(s) failed.")
            } else {
                "Tests failed.".into()
            };
            if let Some(first) = self.failed_tests.first() {
                reason += &format!(" First: {}", first.split(" - ").next().unwrap_or(first));
            }
            return (reason, "Run the failed test alone 3 times: if it passes, the PC was busy; if not, it is a real bug.".into());
        }
        if let Some(module) = group(re!(r"No module named '([^']+)'"), 1) {
            return (
                format!("Python is missing the module {module}."),
                "Install it in the environment that runs this command.".into(),
            );
        }
        if has("PyInstaller failed") {
            return pair(
                "PyInstaller could not package the app.",
                "Close the app if it is open, then rebuild.",
            );
        }
        if let Some(first) = self
            .errors
            .iter()
            .find(|e| re!(GENERIC).is_match(e) || self.own_pattern(e))
        {
            return (
                format!("Error: {}", cut(first.trim(), 160)),
                "Fix that and run it again.".into(),
            );
        }
        pair(
            "A step stopped with an error; the lines below show it.",
            "Read the lines shown, or press Copy and paste them to Claude.",
        )
    }

    /// The profile's steps, else the order of the last passed build.
    fn order(&self, h: Option<&History>) -> Vec<String> {
        if let Some(task) = &self.task {
            return vec![task.clone()];
        }
        let mut names = self.plan.clone();
        if names.is_empty() {
            names = h
                .and_then(|h| h.plans.get(self.project.as_deref().unwrap_or("")))
                .cloned()
                .unwrap_or_default();
        }
        for (step, _) in &self.times {
            if !names.contains(step) {
                names.push(step.clone());
            }
        }
        names
    }

    pub fn current_stage(&self) -> String {
        self.stage_in(self.order(None))
    }

    pub fn current_stage_in(&self, h: &History) -> String {
        self.stage_in(self.order(Some(h)))
    }

    fn stage_in(&self, order: Vec<String>) -> String {
        if let Some(task) = &self.task {
            return if self.time(task).is_none() {
                task.clone()
            } else {
                "finishing up".into()
            };
        }
        if (self.done > 0 || self.partial_done > 0) && self.time("tests").is_none() {
            return "tests".into();
        }
        let Some((last, _)) = self.times.last() else {
            return order.first().cloned().unwrap_or_else(|| "starting".into());
        };
        match order.iter().position(|n| n == last) {
            Some(i) if i + 1 < order.len() => order[i + 1].clone(),
            _ if self.state == State::Running
                && order.len() == self.times.len()
                && self.plan.is_empty() =>
            {
                "next step".into()
            }
            _ => "finishing up".into(),
        }
    }

    fn in_stage(&self, now: f64) -> f64 {
        match self.stage_start {
            Some(start) => (now - start).max(0.0),
            None => (now - self.created - self.times.iter().map(|(_, t)| t).sum::<f64>()).max(0.0),
        }
    }

    fn fraction_in_stage(&self, h: &History, stage: &str, now: f64) -> (Option<f64>, String) {
        if stage == "tests" {
            let done = self.done + self.partial_done;
            let total = h.names.len().max(done);
            let fraction = if self.percent > 0 && self.partial_done == 0 {
                Some(self.percent as f64 / 100.0)
            } else {
                (total > 0).then(|| done as f64 / total as f64)
            };
            let at = h
                .names
                .get(done)
                .map(|n| n.split("::").next().unwrap_or("").replace("tests.", ""));
            let at = at.map(|w| format!(" ({w})")).unwrap_or_default();
            return (fraction, format!("test {done} of about {total}{at}"));
        }
        if stage.contains("PyInstaller") && self.phase > 0 {
            return (
                Some(self.phase as f64 / 5.0),
                format!("PyInstaller part {} of 5: {}", self.phase, self.phase_name),
            );
        }
        if !self.crate_name.is_empty() && !stage.contains("test") {
            let total = h.crates.max(self.crates);
            let fraction = (h.crates > 0).then(|| self.crates as f64 / total as f64);
            return (
                fraction,
                format!("Rust crate {}: {}", self.crates, self.crate_name),
            );
        }
        if stage.contains("smoke") && self.smoke > 0 {
            return (None, format!("smoke check {}", self.smoke));
        }
        match h.usual(self.kind, stage) {
            Some(usual) if usual > 0.0 => (
                Some((self.in_stage(now) / usual).min(0.97)),
                "measured by usual time".into(),
            ),
            _ => (None, "no progress detail for this step".into()),
        }
    }

    pub fn outlook(&self, h: &History, now: f64) -> Outlook {
        let order = self.order(Some(h));
        let current = self.current_stage_in(h);
        let inside = self.in_stage(now);
        let (mut low, mut high, mut mid) = (0.0, 0.0, 0.0);
        let mut o = Outlook {
            in_stage: inside,
            ..Default::default()
        };
        let mut start = order.iter().position(|n| *n == current).unwrap_or(0);
        if current == "finishing up" {
            start = order.len();
        }
        for name in order.iter().skip(start) {
            let name = name.as_str();
            let samples = h.samples(self.kind, name);
            let Some(m) = median(&samples) else {
                o.unknown.push(name.to_string());
                continue;
            };
            let lo = samples.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if name != current {
                mid += m;
                low += lo;
                high += hi;
                continue;
            }
            o.usual = Some(m);
            if inside > m * 1.1 + 10.0 {
                o.over = format!(
                    "{current} is over its usual {} by {}",
                    span(m),
                    span(inside - m)
                );
            }
            let done = self.done + self.partial_done;
            let total = h.names.len();
            let left = if name == "tests"
                && total > 0
                && done as f64 > total as f64 * 0.1
                && inside > 60.0
            {
                if total > done {
                    inside * (total - done) as f64 / done as f64
                } else {
                    0.0
                }
            } else {
                let target = if inside <= m {
                    m
                } else {
                    hi.max(inside * 1.15)
                };
                (target - inside).max(0.0)
            };
            mid += left;
            low += if lo != hi {
                left.min((lo - inside).max(0.0))
            } else {
                left * 0.85
            };
            high += (left * 1.2).max(hi - inside);
        }
        let overhead = h
            .overhead
            .get(self.kind)
            .and_then(|v| median(v))
            .unwrap_or(0.0);
        if start < order.len() {
            mid += overhead;
            low += overhead;
            high += overhead;
        }
        o.current = current;
        o.left = mid;
        o.low = low;
        o.high = high;
        o
    }

    pub fn tests_failed(&self) -> usize {
        (self.bad + self.partial_bad).max(self.failed_tests.len())
    }

    pub fn snapshot(&self, h: &History, now: f64) -> Value {
        let end = self.ended.unwrap_or(now);
        let o = self.outlook(h, now);
        let elapsed = (end - self.created).max(0.0);
        let broke = if self.state == State::Stopped {
            self.failed_step()
        } else {
            String::new()
        };
        let mut steps = vec![];
        for name in self.order(Some(h)) {
            let name = name.as_str();
            let usual = h.usual(self.kind, name);
            let time = self.time(name);
            if name == broke {
                steps.push(json!({"name": name, "state": "failed", "seconds": round(time.unwrap_or(0.0)), "usual": usual}));
            } else if let Some(t) = time {
                steps.push(
                    json!({"name": name, "state": "done", "seconds": round(t), "usual": usual}),
                );
            } else if name == o.current && self.state == State::Running {
                steps.push(json!({"name": name, "state": "now", "seconds": round(o.in_stage), "usual": usual}));
            } else {
                steps.push(json!({"name": name, "state": "todo", "seconds": null, "usual": usual}));
            }
        }
        let step = if broke.is_empty() {
            o.current.clone()
        } else {
            broke
        };
        let mut data = json!({
            "last_line": self.last_line, "counter": self.counter(),
            "id": self.id, "state": self.state.name(), "kind": self.kind, "log": self.path.to_string_lossy(),
            "started": self.created, "elapsed": round(elapsed),
            "step": step, "tests": {"done": self.done + self.partial_done, "failed": self.tests_failed()},
            "steps": steps, "quiet_for": round(now - self.last_output),
        });
        if let (Some(project), Some(map)) = (&self.project, data.as_object_mut()) {
            map.insert("project".into(), json!(project));
        }
        if self.state == State::Running {
            let (fraction, label) = self.fraction_in_stage(h, &o.current, now);
            let step_fraction = match o.usual {
                Some(u) if u > 0.0 => Some((o.in_stage / u).min(0.97)),
                _ => fraction,
            };
            if let Some(map) = data.as_object_mut() {
                let extra = json!({
                    "percent": round(100.0 * elapsed / (elapsed + o.left).max(1.0)), "left": round(o.left),
                    "finish": now + o.left, "finish_low": now + o.low, "finish_high": now + o.high,
                    "over": o.over, "unknown": o.unknown, "step_fraction": step_fraction,
                    "sub_fraction": fraction, "sub_label": label,
                });
                if let Value::Object(extra) = extra {
                    map.extend(extra);
                }
                // Nothing to estimate from (a new command, or a step never timed): say so rather than guess.
                if !o.unknown.is_empty()
                    || self
                        .task
                        .as_ref()
                        .is_some_and(|t| h.usual(self.kind, t).is_none())
                {
                    map.insert("percent".into(), json!(self.test_percent()));
                    map.insert("no_estimate".into(), json!(true));
                }
            }
        }
        data
    }

    /// Which test file is running and where in it, from the order of past runs.
    fn test_position(&self, h: &History) -> Option<Value> {
        if h.names.is_empty() {
            return None;
        }
        let at = (self.done + self.partial_done).min(h.names.len() - 1);
        let file = |i: usize| h.names[i].split("::").next().unwrap_or("");
        let (mut first, mut last) = (at, at);
        while first > 0 && file(first - 1) == file(at) {
            first -= 1;
        }
        while last + 1 < h.names.len() && file(last + 1) == file(at) {
            last += 1;
        }
        Some(
            json!({"file": file(at).replace("tests.", ""), "test": h.names[at].rsplit("::").next().unwrap_or(""),
                    "n": at - first + 1, "of": last - first + 1}),
        )
    }

    /// What the Copy button puts on the clipboard.
    pub fn summary_text(&self) -> String {
        let (why, next) = if self.state != State::Passed {
            self.diagnose()
        } else {
            Default::default()
        };
        let step = if self.state == State::Stopped {
            self.failed_step()
        } else {
            self.current_stage()
        };
        let mut out = vec![
            format!("Build checks: {}", self.state.name().to_uppercase()),
            format!("Step: {step}"),
            format!("Why: {why}"),
            format!("Next: {next}"),
            format!("Log: {}", self.path.to_string_lossy()),
        ];
        if !self.failed_tests.is_empty() {
            out.push("Failed tests:".into());
            out.extend(self.failed_tests.iter().map(|t| format!("  {t}")));
        }
        out.push("Lines around the first error:".into());
        out.extend(self.key_lines().iter().map(|x| format!("  {x}")));
        out.join("\n")
    }

    pub fn view(&self, h: &History, now: f64) -> Value {
        let mut data = self.snapshot(h, now);
        let mut extra = Map::new();
        let done = self.done + self.partial_done;
        extra.insert("test_total".into(), json!(h.names.len().max(done)));
        if self.state == State::Running && data["step"] == "tests" && self.is_build {
            extra.insert(
                "position".into(),
                self.test_position(h).unwrap_or(Value::Null),
            );
        }
        let from = self.failed_tests.len().saturating_sub(12);
        extra.insert("failed_tests".into(), json!(&self.failed_tests[from..]));
        let from = self.guessed.len().saturating_sub(8);
        let guessed: &[String] = if self.failed_tests.is_empty() {
            &self.guessed[from..]
        } else {
            &[]
        };
        extra.insert("guessed".into(), json!(guessed));
        if matches!(self.state, State::Stopped | State::Unsure) {
            let (why, next) = self.diagnose();
            extra.insert("diagnosis".into(), json!({"step": self.failed_step(), "why": why, "next": next, "lines": self.key_lines()}));
        }
        extra.insert("errors".into(), json!({"context": self.context.iter().take(40).collect::<Vec<_>>(),
                                              "all": self.errors.iter().take(25).collect::<Vec<_>>()}));
        let average = (!self.cpu.is_empty()).then(|| {
            round(self.cpu.iter().map(|&c| c as f64).sum::<f64>() / self.cpu.len() as f64)
        });
        let from = self.summary.len().saturating_sub(6);
        extra.insert("details".into(), json!({
            "warnings": self.warned, "warning_lines": self.warnings.iter().take(15).collect::<Vec<_>>(),
            "summaries": &self.summary[from..], "skipped": self.skipped, "cpu": self.cpu.last(), "cpu_average": average,
        }));
        let mut longest: Vec<&(String, f64)> = self.times.iter().collect();
        longest.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut slow = json!({
            "over": self.slow_spots(h),
            "longest": longest.iter().take(5).filter(|(_, t)| *t >= 1.0)
                .map(|(n, t)| json!({"name": n, "seconds": round(*t)})).collect::<Vec<_>>(),
        });
        if let Some(junit) = self.junit().filter(|_| self.state != State::Running) {
            let mut cases = junit_cases(&junit);
            cases.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
            if !cases.is_empty() {
                slow["tests"] = cases
                    .iter()
                    .take(8)
                    .map(
                        |(n, t)| json!({"name": n, "seconds": (t * 10.0).round_ties_even() / 10.0}),
                    )
                    .collect::<Vec<_>>()
                    .into();
            }
        }
        extra.insert("slow".into(), slow);
        extra.insert("summary".into(), json!(self.summary_text()));
        if let Some(map) = data.as_object_mut() {
            map.extend(extra);
        }
        clean(data)
    }

    pub fn junit(&self) -> Option<PathBuf> {
        let path = self.junit_file.clone()?;
        let written = text::epoch_of(std::fs::metadata(&path).ok()?.modified())?;
        (self.created < written && written < self.ended.unwrap_or_else(text::now) + 120.0)
            .then_some(path)
    }

    pub fn slow_spots(&self, h: &History) -> Vec<String> {
        self.times
            .iter()
            .filter_map(|(name, took)| {
                let usual = h.usual(self.kind, name).filter(|u| *u > 0.0)?;
                (*took > 1.5 * usual && took - usual > 20.0)
                    .then(|| format!("{name} took {}, usually {}", span(*took), span(usual)))
            })
            .collect()
    }

    pub fn slow_report(&self, h: &History) -> String {
        let mut out = vec![
            "# Slow spots".to_string(),
            format!(
                "Run: {}, {}, {}",
                text::stamp_minute(self.ended.unwrap_or_else(text::now)),
                self.state.name().to_uppercase(),
                self.kind
            ),
            String::new(),
            "## Slower than usual".into(),
        ];
        let spots = self.slow_spots(h);
        if spots.is_empty() {
            out.push("- nothing".into());
        }
        out.extend(spots.iter().map(|s| format!("- {s}")));
        out.push(String::new());
        out.push("## Longest steps".into());
        let mut longest: Vec<&(String, f64)> = self.times.iter().collect();
        longest.sort_by(|a, b| b.1.total_cmp(&a.1));
        out.extend(
            longest
                .iter()
                .take(6)
                .map(|(n, t)| format!("- {n}: {}", span(*t))),
        );
        if let Some(junit) = self.junit() {
            let mut cases = junit_cases(&junit);
            cases.sort_by(|a, b| b.1.total_cmp(&a.1));
            out.push(String::new());
            out.push("## Slowest tests".into());
            out.extend(
                cases
                    .iter()
                    .take(10)
                    .map(|(n, t)| format!("- {n}: {t:.1}s")),
            );
            out.push(String::new());
            out.push("## Tests slower than their own history".into());
            let slower: Vec<String> = cases
                .iter()
                .filter_map(|(n, t)| {
                    let u = median(h.tests.get(n)?)?;
                    (*t > 2.0 && *t > 1.5 * u).then(|| format!("- {n}: {t:.1}s, usually {u:.1}s"))
                })
                .take(10)
                .collect();
            if slower.is_empty() {
                out.push("- none".into());
            }
            out.extend(slower);
        }
        text::clean_names(&(out.join("\n") + "\n"))
    }

    /// Add a finished, watched run to the history (never for replays or old logs).
    pub fn record(&self, h: &mut History) {
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let key = format!("{name}|{}", self.created as i64);
        if h.runs.contains(&key) {
            return;
        }
        let mut n = self.times.len();
        if self.state != State::Passed {
            n = n.saturating_sub(1);
        }
        for (step, took) in self.times.iter().take(n) {
            h.add(self.kind, step, *took);
        }
        if self.state == State::Passed && self.task.is_none() && !self.times.is_empty() {
            let order = self.times.iter().map(|(s, _)| s.clone()).collect();
            h.plans
                .insert(self.project.clone().unwrap_or_default(), order);
        }
        if let Some(junit) = self.junit() {
            h.add_junit(&junit);
        }
        if self.crates > 3 {
            h.crates = self.crates;
        }
        h.runs.push(key);
        h.save();
    }
}
