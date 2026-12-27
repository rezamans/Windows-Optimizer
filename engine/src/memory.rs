//! Where the memory goes, and what can be done about it. Closing an app is the only way to get its memory back for
//! good. Freeing moves what idle apps are not using out of RAM; they take back what they need when they are used.
use crate::procs::{checked, Item};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32GetPerformanceInfo, K32GetProcessMemoryInfo, PERFORMANCE_INFORMATION, PROCESS_MEMORY_COUNTERS_EX2};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetForegroundWindow, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, GW_OWNER, WM_CLOSE};

const MB: f64 = 1_048_576.0;

#[derive(Serialize)]
pub struct App {
    app: String,
    title: String,
    /// Memory in RAM that only this app uses, so closing it gives this much back.
    mb: f64,
    count: usize,
    lock: Option<&'static str>,
    /// Windows a person can see and close.
    windows: usize,
    /// Opens at sign-in.
    startup: bool,
    /// How much the same processes grew, and in how many minutes. Zero when it is not remarkable.
    grew_mb: f64,
    minutes: u64,
}
#[derive(Serialize)]
pub struct State {
    total_mb: f64,
    free_mb: f64,
    /// Memory that was promised to programs, and the most Windows can promise with the page file.
    promised_mb: f64,
    limit_mb: f64,
    apps: Vec<App>,
}
/// Available, total, promised and the limit.
fn numbers() -> Result<(f64, f64, f64, f64), String> {
    let mut i = PERFORMANCE_INFORMATION { cb: size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
    // SAFETY: the struct carries its own size, as the call asks.
    if unsafe { K32GetPerformanceInfo(&mut i, i.cb) } == 0 {
        return Err("Windows did not report its memory".into());
    }
    let mb = |pages: usize| pages as f64 * i.PageSize as f64 / MB;
    Ok((mb(i.PhysicalAvailable), mb(i.PhysicalTotal), mb(i.CommitTotal), mb(i.CommitLimit)))
}
/// Windows reports this since 11 22H2. Without it the shared part is counted too.
fn own_mb(p: &Item) -> f64 {
    let mut own = 0;
    let _ = checked(p.pid, p.started, 0, |h| {
        let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        // SAFETY: the larger struct starts with the smaller one, and its true size is passed.
        let ok = unsafe { K32GetProcessMemoryInfo(h, (&raw mut m).cast(), m.cb) } != 0;
        own = if ok { m.PrivateWorkingSetSize } else { 0 };
        ok
    });
    if own > 0 { own as f64 / MB } else { p.mb.min(p.private_mb.max(p.mb * 0.1)) }
}

struct Seen {
    since: Instant,
    first: f64,
    most: f64,
}
type Id = (u32, u64);
static SEEN: Mutex<Option<HashMap<Id, Seen>>> = Mutex::new(None);
/// A program that keeps taking memory grows by a lot, for a while, and does not give it back.
fn remarkable(first: f64, now: f64, most: f64, minutes: u64) -> bool {
    minutes >= 10 && now - first >= 300.0 && now >= first * 1.25 && now >= most * 0.9
}
/// Growth since each process was first seen here. A new browser tab is a new process, so it does not count as growth.
fn growth(all: &[Item]) -> HashMap<Id, (f64, u64)> {
    let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = g.get_or_insert_with(HashMap::new);
    let now: HashMap<Id, f64> = all.iter().map(|p| ((p.pid, p.started), p.private_mb)).collect();
    seen.retain(|k, _| now.contains_key(k));
    now.iter()
        .filter_map(|(k, mb)| {
            let s = seen.entry(*k).or_insert(Seen { since: Instant::now(), first: *mb, most: *mb });
            s.most = s.most.max(*mb);
            let minutes = s.since.elapsed().as_secs() / 60;
            remarkable(s.first, *mb, s.most, minutes).then_some((*k, (mb - s.first, minutes)))
        })
        .collect()
}

/// Main windows of every process: visible, with a title and not part of another window.
fn windows() -> Vec<(u32, usize)> {
    unsafe extern "system" fn one(h: HWND, out: LPARAM) -> i32 {
        // SAFETY: `out` is the list below, which outlives the whole enumeration.
        unsafe {
            if IsWindowVisible(h) != 0 && GetWindow(h, GW_OWNER).is_null() && GetWindowTextLengthW(h) > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(h, &mut pid);
                (*(out as *mut Vec<(u32, usize)>)).push((pid, h as usize));
            }
        }
        1
    }
    let mut v: Vec<(u32, usize)> = vec![];
    // SAFETY: the callback runs only during this call.
    unsafe { EnumWindows(Some(one), &raw mut v as LPARAM) };
    v
}
fn in_front() -> u32 {
    let mut pid = 0;
    // SAFETY: without a window in front the number stays zero.
    unsafe {
        let w = GetForegroundWindow();
        if !w.is_null() {
            GetWindowThreadProcessId(w, &mut pid);
        }
    }
    pid
}

pub fn state() -> Result<State, String> {
    let all = crate::procs::list()?;
    let (grown, shown, boot) = (growth(&all), windows(), crate::startup::opened());
    let mut m: HashMap<String, App> = HashMap::new();
    for p in &all {
        let a = m.entry(p.app.clone()).or_insert_with(|| App { app: p.app.clone(), title: String::new(), mb: 0.0, count: 0, lock: None, windows: 0, startup: boot.contains(&p.app.to_lowercase()), grew_mb: 0.0, minutes: 0 });
        if a.title.is_empty() {
            a.title = p.title.clone();
        }
        a.mb += own_mb(p);
        a.count += 1;
        a.lock = a.lock.or(p.lock);
        a.windows += shown.iter().filter(|w| w.0 == p.pid).count();
        if let Some((mb, minutes)) = grown.get(&(p.pid, p.started)) {
            a.grew_mb += mb;
            a.minutes = a.minutes.max(*minutes);
        }
    }
    let mut apps: Vec<App> = m.into_values().collect();
    apps.sort_by(|a, b| b.mb.total_cmp(&a.mb));
    let (free_mb, total_mb, promised_mb, limit_mb) = numbers()?;
    Ok(State { total_mb, free_mb, promised_mb, limit_mb, apps })
}

#[derive(Serialize, Debug)]
pub struct Freed {
    before_mb: f64,
    after_mb: f64,
    apps: usize,
    /// Processes that need administrator rights, which are left alone.
    refused: usize,
}
/// Only idle programs that belong to the person, never the one in front, Windows, services, security or VPN.
fn idle<'a>(all: &'a [Item], front: &str) -> Vec<&'a Item> {
    all.iter().filter(|p| p.lock.is_none() && p.app != front && p.cpu < 1.0 && p.mb >= 30.0).collect()
}
/// Moves what idle apps are not using out of RAM. Nothing is closed and nothing is lost.
pub fn free(by_itself: bool) -> Result<Freed, String> {
    use windows_sys::Win32::System::Threading::PROCESS_SET_QUOTA;
    let all = crate::procs::list()?;
    let pid = in_front();
    let front = all.iter().find(|p| p.pid == pid).map(|p| p.app.clone()).unwrap_or_default();
    let before_mb = numbers()?.0;
    let (mut done, mut refused) = (vec![], 0);
    for p in idle(&all, &front) {
        // SAFETY: the handle is open for as long as this runs.
        match checked(p.pid, p.started, PROCESS_SET_QUOTA, |h| unsafe { K32EmptyWorkingSet(h) != 0 }) {
            Ok(()) => done.push(p.app.as_str()),
            Err(_) => refused += 1,
        }
    }
    done.sort_unstable();
    done.dedup();
    // Windows writes some of it out first, so the number needs a moment.
    std::thread::sleep(std::time::Duration::from_secs(2));
    let f = Freed { before_mb, after_mb: numbers()?.0, apps: done.len(), refused };
    // The automatic runs are shown on the page, so they do not fill the history.
    if !done.is_empty() && !by_itself {
        let gain = (f.after_mb - f.before_mb).max(0.0);
        crate::history::add(format!("Freed {gain:.0} MB of memory from {} idle apps", f.apps), vec![])?;
    }
    Ok(f)
}

/// Asks an app to close, the way its own X button does, so it can still offer to save. True when it is gone.
pub fn close(app: &str) -> Result<bool, String> {
    let all: Vec<Item> = crate::procs::list()?.into_iter().filter(|p| p.app == app).collect();
    if all.is_empty() {
        return Ok(true);
    }
    if let Some(l) = all.iter().find_map(|p| p.lock) {
        return Err(format!("Protected: {l}"));
    }
    let mine: Vec<usize> = windows().into_iter().filter(|w| all.iter().any(|p| p.pid == w.0)).map(|w| w.1).collect();
    if mine.is_empty() {
        return Err("This app has no window to close".into());
    }
    // SAFETY: a window that is gone by now only makes the call fail.
    let sent = mine.iter().filter(|w| unsafe { PostMessageW(**w as HWND, WM_CLOSE, 0, 0) != 0 }).count();
    if sent == 0 {
        return Err("Windows refused, because this app was opened as administrator".into());
    }
    for _ in 0..12 {
        std::thread::sleep(std::time::Duration::from_millis(400));
        let now = crate::procs::list()?;
        if !now.iter().any(|p| all.iter().any(|a| a.pid == p.pid && a.started == p.started)) {
            crate::history::add(format!("Closed {app}"), vec![])?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn growth_needs_time_size_and_no_return() {
        assert!(remarkable(500.0, 1200.0, 1200.0, 30));
        for (first, now, most, minutes) in [(500.0, 1200.0, 1200.0, 5), (500.0, 700.0, 700.0, 60), (4000.0, 4400.0, 4400.0, 60), (500.0, 900.0, 2000.0, 60)] {
            assert!(!remarkable(first, now, most, minutes), "{first} {now}");
        }
    }
    #[test]
    fn adds_up_and_never_touches_protected_programs() {
        let s = state().unwrap();
        let sum: f64 = s.apps.iter().map(|a| a.mb).sum();
        println!("{:.0} of {:.0} MB free, apps {sum:.0} MB, promised {:.0} of {:.0}", s.free_mb, s.total_mb, s.promised_mb, s.limit_mb);
        assert!(s.total_mb > s.free_mb && s.free_mb > 0.0 && !s.apps.is_empty() && sum > 0.0);
        let all = crate::procs::list().unwrap();
        assert!(idle(&all, "").iter().all(|p| p.lock.is_none() && p.pid != std::process::id()));
        assert!(close("no such app").unwrap());
        if let Some(l) = all.iter().find(|p| p.lock.is_some()) {
            assert!(close(&l.app).is_err());
        }
    }
    /// Starts Notepad-like programs of its own; needs a real desktop. CI runs it.
    #[test]
    #[ignore]
    fn frees_an_idle_program_and_leaves_it_running() {
        // A copy outside the Windows folder, because programs inside it are protected.
        let exe = std::env::temp_dir().join("wo-idle-test.exe");
        std::fs::copy(crate::win::windir().join(r"System32\WindowsPowerShell\v1.0\powershell.exe"), &exe).unwrap();
        let mut c = std::process::Command::new(&exe).args(["-NoProfile", "-Command", "$b=New-Object byte[] 200000000;for($i=0;$i -lt $b.Length;$i+=4096){$b[$i]=1};Start-Sleep 120;$b.Length"]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(12));
        let of = || crate::procs::list().unwrap().into_iter().find(|p| p.pid == c.id()).map(|p| (p.mb, p.lock));
        let before = of().unwrap();
        // This test is its parent, so the engine calls it "This app"; the step itself is checked here.
        let p = crate::procs::list().unwrap().into_iter().find(|p| p.pid == c.id()).unwrap();
        assert!(checked(p.pid, p.started + 100, windows_sys::Win32::System::Threading::PROCESS_SET_QUOTA, |_| panic!("wrong process")).is_err());
        checked(p.pid, p.started, windows_sys::Win32::System::Threading::PROCESS_SET_QUOTA, |h| unsafe { K32EmptyWorkingSet(h) != 0 }).unwrap();
        let after = of().unwrap();
        println!("one idle program: {:.0} MB, then {:.0} MB; own {:.0}", before.0, after.0, own_mb(&p));
        assert!(before.0 > 180.0 && after.0 < before.0 / 2.0, "{before:?} {after:?}");
        assert!(c.try_wait().unwrap().is_none());
        let f = free(false).unwrap();
        println!("whole PC: {f:?}");
        assert!(c.try_wait().unwrap().is_none());
        c.kill().unwrap();
        let _ = c.wait();
        let _ = std::fs::remove_file(exe);
    }
}
