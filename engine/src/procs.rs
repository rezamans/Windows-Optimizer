//! Running processes. Protection is by kind (Windows, services, security, VPN), not by product.
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Serialize)]
pub struct Item {
    pub pid: u32,
    started: u64,
    name: String,
    app: String,
    cpu: f32,
    mb: f64,
    pub lock: Option<&'static str>,
}
static SYS: Mutex<Option<System>> = Mutex::new(None);

fn refresh(s: &mut System) {
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cpu().with_memory().with_exe(UpdateKind::OnlyIfNotSet));
}
fn with<T>(f: impl FnOnce(&System) -> T) -> Result<T, String> {
    let mut g = SYS.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        let mut s = System::new().map_err(|e| e.to_string())?;
        s.refresh_cpu_all();
        refresh(&mut s);
        *g = Some(s);
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    }
    let s = g.as_mut().expect("set above");
    refresh(s);
    Ok(f(s))
}

const CRITICAL: &[&str] = &["system", "registry", "memory compression", "secure system", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "svchost.exe", "dwm.exe", "explorer.exe", "fontdrvhost.exe", "sihost.exe"];
const SECURITY: &[&str] = &["defender", "antivirus", "anti-virus", "endpoint", "security", "firewall"];
const VPN: &[&str] = &["vpn", "wireguard", "tailscale", "zerotier"];

/// When in doubt the answer is "protected".
fn lock(name: &str, exe: Option<&Path>, session: Option<u32>, windir: &Path) -> Option<&'static str> {
    let name = name.to_lowercase();
    if CRITICAL.contains(&name.as_str()) {
        return Some("Windows");
    }
    let Some(exe) = exe.filter(|e| !e.as_os_str().is_empty()) else { return Some("Protected") };
    let path = exe.to_string_lossy().to_lowercase();
    if path.starts_with(&format!(r"{}\", windir.to_string_lossy().to_lowercase())) {
        return Some("Windows");
    }
    if VPN.iter().any(|k| path.contains(k)) {
        return Some("VPN");
    }
    if SECURITY.iter().any(|k| path.contains(k)) {
        return Some("Security");
    }
    match session {
        Some(0) => Some("Service"),
        None => Some("Protected"),
        _ => None,
    }
}
fn lock_of(s: &System, pid: Pid) -> Option<&'static str> {
    let p = s.process(pid)?;
    let me = Pid::from_u32(std::process::id());
    let mut up = Some(pid);
    for _ in 0..8 {
        match up {
            Some(x) if x == me => return Some("This app"),
            Some(x) => up = s.process(x).and_then(|p| p.parent()),
            None => break,
        }
    }
    lock(&p.name().to_string_lossy(), p.exe(), p.session_id().map(|x| x.as_u32()), &crate::win::windir())
}

pub fn list() -> Result<Vec<Item>, String> {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
    with(|s| {
        let mut v: Vec<Item> = s
            .processes()
            .iter()
            .filter(|(pid, _)| pid.as_u32() != 0)
            .map(|(pid, p)| {
                let name = p.name().to_string_lossy().into_owned();
                let app = name.strip_suffix(".exe").or(name.strip_suffix(".EXE")).unwrap_or(&name).to_string();
                Item { pid: pid.as_u32(), started: p.start_time(), app, name, cpu: p.cpu_usage() / cores, mb: p.memory() as f64 / 1e6, lock: lock_of(s, *pid) }
            })
            .collect();
        v.sort_by(|a, b| b.mb.total_cmp(&a.mb));
        v
    })
}
pub fn names() -> Result<Vec<String>, String> {
    with(|s| s.processes().values().map(|p| p.name().to_string_lossy().into_owned()).collect())
}
pub fn memory_by_path() -> Result<HashMap<String, f64>, String> {
    with(|s| {
        let mut m = HashMap::new();
        for p in s.processes().values() {
            if let Some(e) = p.exe() {
                *m.entry(e.to_string_lossy().to_lowercase()).or_insert(0.0) += p.memory() as f64 / 1e6;
            }
        }
        m
    })
}

/// Ends exactly the process that was checked. The open handle keeps its number from being reused meanwhile.
fn terminate(pid: u32, started: u64) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};
    // SAFETY: the handle is checked, used only here and closed once; the out structs outlive the call.
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return Err("Windows refused to end this process".into());
        }
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [c, x, k, u] = &mut t;
        let read = GetProcessTimes(h, c, x, k, u) != 0;
        let secs = (((t[0].dwHighDateTime as u64) << 32) | t[0].dwLowDateTime as u64) / 10_000_000;
        let same = read && secs.saturating_sub(11_644_473_600).abs_diff(started) <= 1;
        let done = same && TerminateProcess(h, 1) != 0;
        CloseHandle(h);
        match (same, done) {
            (false, _) => Err("This process has already ended".into()),
            (_, false) => Err("Windows refused to end this process".into()),
            _ => Ok(()),
        }
    }
}

/// The start time must match too, because Windows reuses process numbers.
pub fn end(pid: u32, started: u64) -> Result<(), String> {
    let name = with(|s| {
        let id = Pid::from_u32(pid);
        let p = s.process(id).filter(|p| p.start_time() == started).ok_or("This process has already ended")?;
        match lock_of(s, id) {
            Some(l) => Err(format!("Protected: {l}")),
            None => Ok(p.name().to_string_lossy().into_owned()),
        }
    })??;
    terminate(pid, started)?;
    crate::history::add(format!("Ended {name}"), vec![]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protects_by_kind() {
        let w = Path::new(r"C:\Windows");
        let l = |n: &str, e: &str, s| lock(n, Some(Path::new(e)), s, w);
        assert_eq!(l("LSASS.exe", r"D:\x\lsass.exe", Some(1)), Some("Windows"));
        assert_eq!(l("taskhostw.exe", r"c:\windows\System32\taskhostw.exe", Some(1)), Some("Windows"));
        assert_eq!(l("a.exe", r"C:\WindowsFake\a.exe", Some(1)), None);
        assert_eq!(l("agent.exe", r"C:\Program Files\Some Agent\agent.exe", Some(0)), Some("Service"));
        assert_eq!(l("ui.exe", r"C:\Program Files\OpenVPN\bin\ui.exe", Some(1)), Some("VPN"));
        assert_eq!(l("av.exe", r"C:\Program Files\X Antivirus\av.exe", Some(1)), Some("Security"));
        assert_eq!(lock("a.exe", None, Some(1), w), Some("Protected"));
        assert_eq!(l("chrome.exe", r"C:\Program Files\Google\Chrome\chrome.exe", Some(1)), None);
    }
    #[test]
    fn ends_only_the_process_that_was_checked() {
        let mut c = std::process::Command::new(crate::win::windir().join(r"System32\cmd.exe")).stdin(std::process::Stdio::piped()).spawn().unwrap();
        let started = list().unwrap().into_iter().find(|p| p.pid == c.id()).unwrap().started;
        assert!(terminate(c.id(), started + 100).is_err());
        assert!(c.try_wait().unwrap().is_none());
        terminate(c.id(), started).unwrap();
        assert_eq!(c.wait().unwrap().code(), Some(1));
    }
    #[test]
    fn never_ends_itself_or_a_reused_pid() {
        let me = list().unwrap().into_iter().find(|p| p.pid == std::process::id()).unwrap();
        assert_eq!(me.lock, Some("This app"));
        assert!(end(me.pid, me.started).is_err());
        assert!(end(me.pid, me.started + 1).unwrap_err().contains("already"));
    }
}
