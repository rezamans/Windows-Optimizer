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
/// Who a process is, and whether it may be ended.
#[derive(Serialize, Clone)]
pub struct Brief {
    pub pid: u32,
    pub started: u64,
    pub app: String,
    pub lock: Option<&'static str>,
}
impl Brief {
    pub fn unknown(pid: u32) -> Self {
        Self { pid, started: 0, app: format!("Process {pid}"), lock: Some("Protected") }
    }
}
pub struct Usage {
    pub by: Brief,
    pub cpu: f32,
    pub mb: f64,
    /// Memory only this process uses, which is what grows when a program leaks.
    pub private_mb: f64,
}
pub struct Snapshot {
    pub cpu: f32,
    pub mem: f64,
    pub all: Vec<Usage>,
}
#[cfg(test)]
impl Snapshot {
    pub fn sample(pid: u32) -> Self {
        let by = Brief { pid, started: 1, app: "a".into(), lock: None };
        Self { cpu: 1.0, mem: 1.0, all: vec![Usage { by, cpu: 1.0, mb: 1.0, private_mb: 1.0 }] }
    }
}
static SYS: Mutex<Option<System>> = Mutex::new(None);

fn refresh(s: &mut System) {
    s.refresh_cpu_usage();
    s.refresh_memory();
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

fn brief(s: &System, pid: Pid) -> Option<Brief> {
    let p = s.process(pid)?;
    let name = p.name().to_string_lossy();
    let app = name.strip_suffix(".exe").or(name.strip_suffix(".EXE")).unwrap_or(&name).to_string();
    Some(Brief { pid: pid.as_u32(), started: p.start_time(), app, lock: lock_of(s, pid) })
}
pub fn briefs() -> Result<HashMap<u32, Brief>, String> {
    with(|s| s.processes().keys().filter_map(|p| Some((p.as_u32(), brief(s, *p)?))).collect())
}
pub fn snapshot() -> Result<Snapshot, String> {
    let cores = cores();
    with(|s| Snapshot {
        cpu: s.global_cpu_usage(),
        mem: s.used_memory() as f64 / (s.total_memory() as f64).max(1.0) * 100.0,
        all: s
            .processes()
            .iter()
            .filter(|(pid, _)| pid.as_u32() != 0)
            .filter_map(|(pid, p)| Some(Usage { by: brief(s, *pid)?, cpu: p.cpu_usage() / cores, mb: p.memory() as f64 / 1e6, private_mb: p.virtual_memory() as f64 / 1e6 }))
            .collect(),
    })
}
/// One program, however many processes it runs.
#[derive(Serialize)]
pub struct Group {
    app: String,
    cpu: f32,
    mb: f64,
    count: u32,
    lock: Option<&'static str>,
}
#[derive(Serialize)]
pub struct Live {
    cpu: f32,
    free_mb: f64,
    total_mb: f64,
    apps: Vec<Group>,
    /// How many smaller programs are summed up in the last block.
    others: usize,
}
/// The largest programs, any busy one, and the rest as a single block.
pub fn live(most: usize) -> Result<Live, String> {
    let s = snapshot()?;
    let (free_mb, total_mb) = with(|s| (s.available_memory() as f64 / 1e6, s.total_memory() as f64 / 1e6))?;
    let mut m: HashMap<String, Group> = HashMap::new();
    for p in s.all {
        let g = m.entry(p.by.app.clone()).or_insert(Group { app: p.by.app, cpu: 0.0, mb: 0.0, count: 0, lock: None });
        g.cpu += p.cpu;
        g.mb += p.mb;
        g.count += 1;
        g.lock = g.lock.or(p.by.lock);
    }
    let mut all: Vec<Group> = m.into_values().collect();
    all.sort_by(|a, b| b.mb.total_cmp(&a.mb));
    let (mut apps, mut rest) = (vec![], vec![]);
    for (i, g) in all.into_iter().enumerate() {
        if i < most || g.cpu >= 2.0 { apps.push(g) } else { rest.push(g) }
    }
    let others = rest.len();
    if others > 0 {
        apps.push(Group { app: "Other programs".into(), cpu: rest.iter().map(|g| g.cpu).sum(), mb: rest.iter().map(|g| g.mb).sum(), count: rest.iter().map(|g| g.count).sum(), lock: None });
    }
    Ok(Live { cpu: s.cpu, free_mb, total_mb, apps, others })
}
fn cores() -> f32 {
    std::thread::available_parallelism().map_or(1, |n| n.get()) as f32
}

pub fn list() -> Result<Vec<Item>, String> {
    let cores = cores();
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
    fn live_map_sums_everything() {
        let l = live(3).unwrap();
        let total: u32 = l.apps.iter().map(|g| g.count).sum();
        assert!(l.others == 0 || l.apps.last().unwrap().app == "Other programs");
        assert!(total as usize >= l.apps.len() && l.total_mb >= l.free_mb && l.free_mb > 0.0);
    }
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
