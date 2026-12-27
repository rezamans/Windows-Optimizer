//! Holds back a heavy app without closing it: less power, or a full pause. What an app had before is written down
//! first, so it can be given back even after a crash of this app. A pause never outlives this app.
use crate::procs::{checked, Item};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Threading::{
    GetPriorityClass, GetProcessInformation, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation, IDLE_PRIORITY_CLASS, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_SET_INFORMATION, PROCESS_SUSPEND_RESUME,
};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSuspendProcess(h: HANDLE) -> i32;
    fn NtResumeProcess(h: HANDLE) -> i32;
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Save,
    Pause,
}
/// One process that is held back, and what it had before.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Held {
    app: String,
    title: String,
    mode: Mode,
    pid: u32,
    started: u64,
    class: u32,
    control: u32,
    state: u32,
}
#[derive(Serialize)]
pub struct Group {
    app: String,
    title: String,
    mode: Mode,
    count: usize,
}
static HELD: Mutex<Option<Vec<Held>>> = Mutex::new(None);

fn file() -> Result<std::path::PathBuf, String> {
    Ok(crate::history::folder()?.join("held.json"))
}
fn all() -> MutexGuard<'static, Option<Vec<Held>>> {
    let mut g = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(file().ok().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
    }
    g
}
fn save(v: &[Held]) -> Result<(), String> {
    let bytes = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    std::fs::write(file()?, bytes).map_err(|e| format!("The old state could not be saved, so nothing was changed: {e}"))
}
fn throttle(h: HANDLE, control: u32, state: u32) -> bool {
    let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: control, StateMask: state };
    // SAFETY: the struct and its true size are passed together, and the handle is open.
    unsafe { SetProcessInformation(h, ProcessPowerThrottling, (&raw const s).cast(), size_of_val(&s) as u32) != 0 }
}
/// What the process has now.
fn before(p: &Item, mode: Mode) -> Result<Held, String> {
    let mut r = Held { app: p.app.clone(), title: p.title.clone(), mode, pid: p.pid, started: p.started, class: 0, control: 0, state: 0 };
    checked(p.pid, p.started, PROCESS_SET_INFORMATION | PROCESS_SUSPEND_RESUME, |h| {
        let mut s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
        // SAFETY: the struct and its true size are passed together, and the handle is open.
        unsafe {
            r.class = GetPriorityClass(h);
            if GetProcessInformation(h, ProcessPowerThrottling, (&raw mut s).cast(), size_of_val(&s) as u32) != 0 {
                (r.control, r.state) = (s.ControlMask, s.StateMask);
            }
        }
        r.class != 0
    })?;
    Ok(r)
}
fn hold(r: &Held) -> Result<(), String> {
    match r.mode {
        // The same two steps as Efficiency mode in Task Manager.
        Mode::Save => checked(r.pid, r.started, PROCESS_SET_INFORMATION, |h| throttle(h, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_EXECUTION_SPEED) && unsafe { SetPriorityClass(h, IDLE_PRIORITY_CLASS) != 0 }),
        Mode::Pause => checked(r.pid, r.started, PROCESS_SUSPEND_RESUME, |h| unsafe { NtSuspendProcess(h) >= 0 }),
    }
}
fn give_back(r: &Held) -> Result<(), String> {
    match r.mode {
        Mode::Save => checked(r.pid, r.started, PROCESS_SET_INFORMATION, |h| throttle(h, r.control, r.state) & unsafe { SetPriorityClass(h, r.class) != 0 }),
        Mode::Pause => checked(r.pid, r.started, PROCESS_SUSPEND_RESUME, |h| unsafe { NtResumeProcess(h) >= 0 }),
    }
}
fn alive(v: &mut Vec<Held>, now: &[Item]) {
    v.retain(|r| now.iter().any(|p| p.pid == r.pid && p.started.abs_diff(r.started) <= 1));
}
/// Writes down first, then acts, so a crash in between loses nothing.
fn apply(v: &mut Vec<Held>, list: &[&Item], mode: Mode) -> Result<usize, String> {
    let new: Vec<Held> = list.iter().filter_map(|p| before(p, mode).ok()).collect();
    if new.is_empty() {
        return Err("Windows refused, because this app was opened as administrator".into());
    }
    let mut next = v.clone();
    next.extend(new.iter().cloned());
    save(&next)?;
    let done: Vec<Held> = new.into_iter().filter(|r| hold(r).is_ok()).collect();
    let n = done.len();
    v.extend(done);
    save(v)?;
    if n == 0 { Err("Windows refused this step".into()) } else { Ok(n) }
}
pub fn list() -> Result<Vec<Group>, String> {
    let mut g = all();
    let v = g.get_or_insert_default();
    if v.is_empty() {
        return Ok(vec![]);
    }
    alive(v, &crate::procs::list()?);
    let mut out: Vec<Group> = vec![];
    for r in v.iter() {
        match out.iter_mut().find(|x| x.app == r.app) {
            Some(x) => x.count += 1,
            None => out.push(Group { app: r.app.clone(), title: r.title.clone(), mode: r.mode, count: 1 }),
        }
    }
    Ok(out)
}
/// `mode` is "save", "pause" or "normal". Answers how many processes were reached.
pub fn set(app: &str, mode: &str) -> Result<usize, String> {
    let mode = match mode {
        "save" => Some(Mode::Save),
        "pause" => Some(Mode::Pause),
        "normal" => None,
        _ => return Err("Unknown step".into()),
    };
    let now = crate::procs::list()?;
    let mine: Vec<&Item> = now.iter().filter(|p| p.app == app).collect();
    if let (Some(_), Some(l)) = (mode, mine.iter().find_map(|p| p.lock)) {
        return Err(format!("Protected: {l}"));
    }
    let mut g = all();
    let v = g.get_or_insert_default();
    alive(v, &now);
    let (held, rest): (Vec<Held>, Vec<Held>) = v.drain(..).partition(|r| r.app == app);
    *v = rest;
    // Whatever could not be given back stays on the list, so it can be tried again.
    let left: Vec<Held> = held.iter().filter(|r| give_back(r).is_err()).cloned().collect();
    let back = held.len() - left.len();
    let stuck = !left.is_empty();
    v.extend(left);
    save(v)?;
    if stuck {
        return Err("Windows refused this step for a part of the app".into());
    }
    let Some(mode) = mode else {
        crate::history::add(format!("{app} runs normally again"), vec![])?;
        return Ok(back);
    };
    if mine.is_empty() {
        return Err("This app is no longer running".into());
    }
    let n = apply(v, &mine, mode)?;
    crate::history::add(format!("{} {app}", if mode == Mode::Save { "Saving power on" } else { "Paused" }), vec![])?;
    Ok(n)
}
/// Apps open new processes while they run. Those of an app that is held back join it.
pub fn follow() -> Result<(), String> {
    let mut g = all();
    let v = g.get_or_insert_default();
    if v.is_empty() {
        return Ok(());
    }
    let now = crate::procs::list()?;
    alive(v, &now);
    let mut apps: Vec<(String, Mode)> = v.iter().map(|r| (r.app.clone(), r.mode)).collect();
    apps.sort_by(|a, b| a.0.cmp(&b.0));
    apps.dedup_by(|a, b| a.0 == b.0);
    for (app, mode) in apps {
        let new: Vec<&Item> = now.iter().filter(|p| p.app == app && p.lock.is_none() && !v.iter().any(|r| r.pid == p.pid)).collect();
        if !new.is_empty() {
            let _ = apply(v, &new, mode);
        }
    }
    save(v)
}
/// When this app closes, and when it starts after a crash: nothing stays paused without a way to continue it.
pub fn end_pauses() {
    let mut g = all();
    let v = g.get_or_insert_default();
    if v.iter().any(|r| r.mode == Mode::Pause) {
        v.retain(|r| r.mode == Mode::Save || give_back(r).is_err_and(|e| e.contains("refused")));
        let _ = save(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn protected_and_unknown_apps_are_refused() {
        assert!(set("x", "stop").is_err() && set("no such app", "pause").is_err());
        if let Some(p) = crate::procs::list().unwrap().iter().find(|p| p.lock.is_some()) {
            assert!(set(&p.app, "pause").is_err() && set(&p.app, "save").is_err());
        }
    }
    #[test]
    #[ignore = "needs real Windows"]
    fn a_busy_program_is_slowed_paused_and_given_back() {
        let ps = crate::win::windir().join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut c = std::process::Command::new(ps).args(["-NoProfile", "-Command", "while($true){}"]).spawn().unwrap();
        std::thread::sleep(Duration::from_secs(4));
        let p = crate::procs::list().unwrap().into_iter().find(|p| p.pid == c.id()).unwrap();
        let used = || {
            let mut t = 0;
            checked(p.pid, p.started, 0, |h| {
                let mut f: [windows_sys::Win32::Foundation::FILETIME; 4] = Default::default();
                let [a, b, k, u] = &mut f;
                // SAFETY: the out structs outlive the call.
                let ok = unsafe { windows_sys::Win32::System::Threading::GetProcessTimes(h, a, b, k, u) } != 0;
                t = u.dwLowDateTime as u64 / 10_000;
                ok
            })
            .unwrap();
            t
        };
        let during = || {
            let a = used();
            std::thread::sleep(Duration::from_secs(2));
            used().saturating_sub(a)
        };
        let old = before(&p, Mode::Save).unwrap();
        hold(&old).unwrap();
        let slow = before(&p, Mode::Save).unwrap();
        assert_eq!((slow.class, slow.state & 1), (IDLE_PRIORITY_CLASS, 1));
        give_back(&old).unwrap();
        let back = before(&p, Mode::Save).unwrap();
        assert_eq!((back.class, back.control, back.state), (old.class, old.control, old.state));
        let stop = before(&p, Mode::Pause).unwrap();
        let busy = during();
        hold(&stop).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let paused = during();
        give_back(&stop).unwrap();
        let again = during();
        println!("processor time in 2 s: running {busy} ms, paused {paused} ms, continued {again} ms");
        c.kill().unwrap();
        let _ = c.wait();
        assert!(busy > 500 && paused < 30 && again > 500);
        assert!(hold(&stop).is_err());
    }
}
