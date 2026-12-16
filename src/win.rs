// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
//! Every Windows call the monitor makes.  The only place with `unsafe`: one OS call per block.
#![allow(non_snake_case, clippy::upper_case_acronyms)]
use std::ffi::c_void;

type HANDLE = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FILETIME {
    low: u32,
    high: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SYSTEMTIME {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[repr(C)]
struct PROCESSENTRY32W {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    pri: i32,
    flags: u32,
    exe: [u16; 260],
}

#[repr(C)]
#[derive(Default)]
struct MEMCOUNTERS {
    cb: u32,
    faults: u32,
    peak_ws: usize,
    ws: usize,
    rest: [usize; 6],
}

#[repr(C)]
#[derive(Default)]
struct IOCOUNTERS {
    ops: [u64; 3],
    bytes: [u64; 3],
}

#[repr(C)]
#[derive(Default)]
struct MEMSTATUS {
    length: u32,
    load: u32,
    total_phys: u64,
    avail_phys: u64,
    rest: [u64; 5],
}

#[repr(C)]
struct UNICODE_STRING {
    length: u16,
    maximum: u16,
    buffer: *const u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
    fn Process32FirstW(snap: HANDLE, entry: *mut PROCESSENTRY32W) -> i32;
    fn Process32NextW(snap: HANDLE, entry: *mut PROCESSENTRY32W) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> HANDLE;
    fn CloseHandle(handle: HANDLE) -> i32;
    fn GetProcessTimes(
        h: HANDLE,
        c: *mut FILETIME,
        e: *mut FILETIME,
        k: *mut FILETIME,
        u: *mut FILETIME,
    ) -> i32;
    fn GetProcessIoCounters(h: HANDLE, io: *mut IOCOUNTERS) -> i32;
    fn K32GetProcessMemoryInfo(h: HANDLE, m: *mut MEMCOUNTERS, cb: u32) -> i32;
    fn K32EmptyWorkingSet(h: HANDLE) -> i32;
    fn GlobalMemoryStatusEx(m: *mut MEMSTATUS) -> i32;
    fn GetSystemTimes(idle: *mut FILETIME, kernel: *mut FILETIME, user: *mut FILETIME) -> i32;
    fn GetCurrentProcess() -> HANDLE;
    fn SetPriorityClass(h: HANDLE, class: u32) -> i32;
    fn FileTimeToSystemTime(ft: *const FILETIME, st: *mut SYSTEMTIME) -> i32;
    fn SystemTimeToFileTime(st: *const SYSTEMTIME, ft: *mut FILETIME) -> i32;
    fn SystemTimeToTzSpecificLocalTime(
        tz: *const c_void,
        utc: *const SYSTEMTIME,
        local: *mut SYSTEMTIME,
    ) -> i32;
    fn TzSpecificLocalTimeToSystemTime(
        tz: *const c_void,
        local: *const SYSTEMTIME,
        utc: *mut SYSTEMTIME,
    ) -> i32;
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(
        h: HANDLE,
        class: i32,
        info: *mut c_void,
        len: u32,
        ret: *mut u32,
    ) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(cb: unsafe extern "system" fn(HANDLE, isize) -> i32, data: isize) -> i32;
    fn GetWindowTextW(w: HANDLE, text: *mut u16, max: i32) -> i32;
    fn IsWindowVisible(w: HANDLE) -> i32;
    fn IsIconic(w: HANDLE) -> i32;
    fn ShowWindow(w: HANDLE, cmd: i32) -> i32;
    fn SetForegroundWindow(w: HANDLE) -> i32;
    fn GetForegroundWindow() -> HANDLE;
    fn GetWindowThreadProcessId(w: HANDLE, pid: *mut u32) -> u32;
}

const EPOCH: f64 = 11_644_473_600.0;

fn seconds(ft: FILETIME) -> f64 {
    (((ft.high as u64) << 32) | ft.low as u64) as f64 / 1e7
}

fn filetime(epoch: f64) -> FILETIME {
    let ticks = ((epoch + EPOCH) * 1e7) as u64;
    FILETIME {
        low: ticks as u32,
        high: (ticks >> 32) as u32,
    }
}

/// (year, month, day, hour, minute, second) in this PC's time zone.
pub fn local(epoch: f64) -> (u16, u16, u16, u16, u16, u16) {
    let ft = filetime(epoch);
    let mut utc = SYSTEMTIME::default();
    let mut out = SYSTEMTIME::default();
    // SAFETY: both pointers are to live, correctly sized structs.
    unsafe { FileTimeToSystemTime(&ft, &mut utc) };
    // SAFETY: a null zone means the current one; both structs are live.
    unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut out) };
    (
        out.year, out.month, out.day, out.hour, out.minute, out.second,
    )
}

/// The reverse of `local`: seconds since 1970 for a local date and time.
pub fn from_local(
    year: u16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
) -> Option<f64> {
    let st = SYSTEMTIME {
        year,
        month,
        day,
        hour,
        minute,
        second,
        ..Default::default()
    };
    let mut utc = SYSTEMTIME::default();
    let mut ft = FILETIME::default();
    // SAFETY: a null zone means the current one; both structs are live.
    let a = unsafe { TzSpecificLocalTimeToSystemTime(std::ptr::null(), &st, &mut utc) };
    // SAFETY: both pointers are to live structs.
    let b = unsafe { SystemTimeToFileTime(&utc, &mut ft) };
    (a != 0 && b != 0).then(|| seconds(ft) - EPOCH)
}

/// Every running process as (pid, parent pid, exe name).
pub fn processes() -> Vec<(u32, u32, String)> {
    let mut found = Vec::new();
    // SAFETY: no pointers; the handle is closed below.
    let snap = unsafe { CreateToolhelp32Snapshot(2, 0) };
    if snap as isize == -1 {
        return found;
    }
    // SAFETY: an all-zero PROCESSENTRY32W is a valid value for the API to fill.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.size = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    // SAFETY: snap is a valid snapshot and entry has its size set.
    let mut ok = unsafe { Process32FirstW(snap, &mut entry) };
    while ok != 0 {
        let end = entry
            .exe
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.exe.len());
        found.push((
            entry.pid,
            entry.parent,
            String::from_utf16_lossy(&entry.exe[..end]),
        ));
        // SAFETY: same snapshot and entry as above.
        ok = unsafe { Process32NextW(snap, &mut entry) };
    }
    // SAFETY: snap came from CreateToolhelp32Snapshot and is closed once.
    unsafe { CloseHandle(snap) };
    found
}

/// An open process handle that closes itself.  It never has the right to end a process.
pub struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenProcess and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

pub struct Usage {
    /// Seconds since 1970.
    pub created: f64,
    pub cpu: f64,
    pub rss: u64,
    pub io: u64,
}

impl Process {
    pub fn query(pid: u32) -> Option<Self> {
        // SAFETY: no pointers. 0x1000 = query limited information.
        let h = unsafe { OpenProcess(0x1000, 0, pid) };
        (!h.is_null()).then(|| Self(h))
    }

    /// Only what trimming needs: set quota and query.
    pub fn trimmable(pid: u32) -> Option<Self> {
        // SAFETY: no pointers.
        let h = unsafe { OpenProcess(0x0100 | 0x0400, 0, pid) };
        (!h.is_null()).then(|| Self(h))
    }

    pub fn usage(&self) -> Usage {
        let mut t = [FILETIME::default(); 4];
        let [c, e, k, u] = &mut t;
        // SAFETY: four distinct live FILETIMEs.
        unsafe { GetProcessTimes(self.0, c, e, k, u) };
        let mut mem = MEMCOUNTERS {
            cb: std::mem::size_of::<MEMCOUNTERS>() as u32,
            ..Default::default()
        };
        let cb = mem.cb;
        // SAFETY: mem is live and cb is its size.
        unsafe { K32GetProcessMemoryInfo(self.0, &mut mem, cb) };
        let mut io = IOCOUNTERS::default();
        // SAFETY: io is live.
        unsafe { GetProcessIoCounters(self.0, &mut io) };
        Usage {
            created: seconds(t[0]) - EPOCH,
            cpu: seconds(t[2]) + seconds(t[3]),
            rss: mem.ws as u64,
            io: io.bytes.iter().sum(),
        }
    }

    pub fn command_line(&self) -> String {
        let mut size = 0u32;
        // SAFETY: a null buffer of length 0 only asks for the size.
        unsafe { NtQueryInformationProcess(self.0, 60, std::ptr::null_mut(), 0, &mut size) };
        if size == 0 || size > 200_000 {
            return String::new();
        }
        // u64 elements keep the UNICODE_STRING header aligned.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let len = (buf.len() * 8) as u32;
        // SAFETY: buf is live and len is its size in bytes.
        let status = unsafe {
            NtQueryInformationProcess(self.0, 60, buf.as_mut_ptr().cast(), len, &mut size)
        };
        if status != 0 {
            return String::new();
        }
        // SAFETY: on success the buffer begins with a UNICODE_STRING.
        let text = unsafe { &*(buf.as_ptr() as *const UNICODE_STRING) };
        if text.buffer.is_null() {
            return String::new();
        }
        // SAFETY: the string it describes lies inside buf, which is still alive.
        let wide = unsafe { std::slice::from_raw_parts(text.buffer, text.length as usize / 2) };
        String::from_utf16_lossy(wide)
    }

    pub fn empty_working_set(&self) -> bool {
        // SAFETY: the handle was opened with the quota right.
        unsafe { K32EmptyWorkingSet(self.0) != 0 }
    }
}

/// (busy, total) processor seconds since boot.
pub fn system_times() -> (f64, f64) {
    let (mut idle, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: three live FILETIMEs.
    unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    let total = seconds(kernel) + seconds(user);
    (total - seconds(idle), total)
}

/// (percent of memory in use, free megabytes).
pub fn memory() -> (u32, u64) {
    let mut m = MEMSTATUS {
        length: std::mem::size_of::<MEMSTATUS>() as u32,
        ..Default::default()
    };
    // SAFETY: m is live and its length is set.
    unsafe { GlobalMemoryStatusEx(&mut m) };
    (m.load, m.avail_phys / 1_048_576)
}

/// Below normal, so the monitor never slows a build.
pub fn lower_priority() {
    // SAFETY: returns a pseudo handle for this process.
    let me = unsafe { GetCurrentProcess() };
    // SAFETY: changes only this process's priority class.
    unsafe { SetPriorityClass(me, 0x4000) };
}

pub fn foreground_pid() -> u32 {
    // SAFETY: no arguments.
    let window = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    // SAFETY: pid is live; a null window leaves it 0.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

/// The page's title, alone or after a percent or a result mark.  Not another "... Spine".
fn own_title(title: &str) -> bool {
    title.strip_suffix("Spine").is_some_and(|before| {
        before.is_empty()
            || before.ends_with("% ")
            || (before.ends_with(' ') && before.chars().count() == 2)
    })
}

unsafe extern "system" fn find_ours(window: HANDLE, data: isize) -> i32 {
    let mut title = [0u16; 200];
    // SAFETY: title holds 200 characters.
    let n = unsafe { GetWindowTextW(window, title.as_mut_ptr(), 200) };
    let text = String::from_utf16_lossy(&title[..n.max(0) as usize]);
    // SAFETY: window was handed to us by EnumWindows.
    if own_title(&text) && unsafe { IsWindowVisible(window) } != 0 {
        // SAFETY: data is the address of `found` in focus_window, alive for the whole call.
        unsafe { *(data as *mut isize) = window as isize };
    }
    1
}

/// Brings the monitor's own window forward if one is open.
pub fn focus_window() -> bool {
    let mut found: isize = 0;
    // SAFETY: the callback only writes to `found`, which outlives the call.
    unsafe { EnumWindows(find_ours, &mut found as *mut isize as isize) };
    if found == 0 {
        return false;
    }
    let window = found as HANDLE;
    // SAFETY: window came from EnumWindows.
    if unsafe { IsIconic(window) } != 0 {
        // SAFETY: same window; 9 = restore.
        unsafe { ShowWindow(window, 9) };
    }
    // SAFETY: same window.
    unsafe { SetForegroundWindow(window) };
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_its_own_window_counts() {
        assert!(["Spine", "48% Spine", "\u{2713} Spine"]
            .iter()
            .all(|t| super::own_title(t)));
        assert!(!super::own_title("Acme Spine"));
    }

    /// Free RAM's one action, on a process of our own only.
    #[test]
    fn trimming_a_process_leaves_it_running() {
        let mut child = std::process::Command::new("ping")
            .args(["-n", "5", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("ping");
        let trimmed = super::Process::trimmable(child.id()).is_some_and(|p| p.empty_working_set());
        let alive = child.try_wait().expect("wait").is_none();
        let _ = child.kill();
        let _ = child.wait();
        assert!(trimmed && alive);
    }
}
