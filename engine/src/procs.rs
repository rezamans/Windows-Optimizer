//! Running processes. Protection is by kind (Windows, services, security, VPN), not by product.
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Serialize)]
pub struct Item {
    pub pid: u32,
    pub started: u64,
    pub name: String,
    pub app: String,
    /// What the maker calls it, from the program file.
    pub title: String,
    pub cpu: f32,
    gpu: f64,
    pub mb: f64,
    io: f64,
    threads: u32,
    pub parent: u32,
    pub lock: Option<&'static str>,
    /// Memory only this process uses, in RAM or in the page file.
    #[serde(skip)]
    pub private_mb: f64,
}
/// What the side panel shows about one process.
#[derive(Serialize)]
pub struct Detail {
    path: String,
    command: String,
    parent: String,
    started: u64,
    threads: u32,
    handles: Option<u32>,
    private_mb: f64,
    io_total: f64,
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
    /// Bytes read and written since the process started.
    io: u64,
}
pub struct Snapshot {
    pub cpu: f32,
    pub mem: f64,
    cores: Vec<f32>,
    free_mb: f64,
    total_mb: f64,
    pub all: Vec<Usage>,
}
#[cfg(test)]
impl Snapshot {
    pub fn sample(pid: u32) -> Self {
        let by = Brief { pid, started: 1, app: "a".into(), lock: None };
        Self { cpu: 1.0, mem: 1.0, cores: vec![], free_mb: 1.0, total_mb: 1.0, all: vec![Usage { by, cpu: 1.0, mb: 1.0, private_mb: 1.0, io: 0 }] }
    }
}
/// Sizes follow Windows, where 1 MB is 1024 x 1024 bytes.
const MB: f64 = 1_048_576.0;
static SYS: Mutex<Option<System>> = Mutex::new(None);

fn refresh(s: &mut System) {
    s.refresh_cpu_usage();
    s.refresh_memory();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cpu().with_memory().with_disk_usage().with_exe(UpdateKind::OnlyIfNotSet));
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
pub const VPN: &[&str] = &["vpn", "wireguard", "tailscale", "zerotier"];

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
fn io(p: &sysinfo::Process) -> u64 {
    let d = p.disk_usage();
    d.total_read_bytes.saturating_add(d.total_written_bytes)
}
/// Where the running copies of a program are stored.
pub fn files_of(app: &str) -> Result<Vec<String>, String> {
    with(|s| {
        let mut v: Vec<String> = s.processes().iter().filter(|(pid, _)| brief(s, **pid).is_some_and(|b| b.app == app)).filter_map(|(_, p)| Some(p.exe()?.to_string_lossy().into_owned())).collect();
        v.sort();
        v.dedup();
        v
    })
}
pub fn snapshot() -> Result<Snapshot, String> {
    let cores = cores();
    with(|s| Snapshot {
        cpu: s.global_cpu_usage(),
        mem: s.used_memory() as f64 / (s.total_memory() as f64).max(1.0) * 100.0,
        cores: s.cpus().iter().map(|c| c.usage()).collect(),
        free_mb: s.available_memory() as f64 / MB,
        total_mb: s.total_memory() as f64 / MB,
        all: s
            .processes()
            .iter()
            .filter(|(pid, _)| pid.as_u32() != 0)
            .filter_map(|(pid, p)| Some(Usage { by: brief(s, *pid)?, cpu: p.cpu_usage() / cores, mb: p.memory() as f64 / MB, private_mb: p.virtual_memory() as f64 / MB, io: io(p) }))
            .collect(),
    })
}
/// One program, however many processes it runs.
#[derive(Serialize)]
pub struct Group {
    app: String,
    cpu: f32,
    mb: f64,
    /// Bytes read and written each second, files and devices together.
    io: f64,
    count: u32,
    lock: Option<&'static str>,
}
#[derive(Serialize)]
pub struct Live {
    cpu: f32,
    /// Use of each logical processor, in percent.
    cores: Vec<f32>,
    free_mb: f64,
    total_mb: f64,
    apps: Vec<Group>,
    /// How many smaller programs are summed up in the last entry.
    others: usize,
}
/// The last live reading: when, and the bytes each process had moved by then.
type Moved = (Instant, HashMap<(u32, u64), u64>);
static MOVED: Mutex<Option<Moved>> = Mutex::new(None);
/// Bytes each second since the last reading. A process seen for the first time has no rate yet.
fn rates(now: HashMap<(u32, u64), u64>) -> HashMap<(u32, u64), f64> {
    let mut g = MOVED.lock().unwrap_or_else(|e| e.into_inner());
    let out = now
        .iter()
        .map(|(k, v)| (*k, g.as_ref().and_then(|(t, m)| Some(v.saturating_sub(*m.get(k)?) as f64 / t.elapsed().as_secs_f64().max(0.5))).unwrap_or(0.0)))
        .collect();
    *g = Some((Instant::now(), now));
    out
}

/// The largest programs, any busy one, and the rest as a single entry.
pub fn live(most: usize) -> Result<Live, String> {
    let s = snapshot()?;
    let io = rates(s.all.iter().map(|p| ((p.by.pid, p.by.started), p.io)).collect());
    let mut m: HashMap<String, Group> = HashMap::new();
    for p in s.all {
        let io = io[&(p.by.pid, p.by.started)];
        let g = m.entry(p.by.app.clone()).or_insert(Group { app: p.by.app, cpu: 0.0, mb: 0.0, io: 0.0, count: 0, lock: None });
        g.cpu += p.cpu;
        g.mb += p.mb;
        g.io += io;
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
        apps.push(Group { app: "Other programs".into(), cpu: rest.iter().map(|g| g.cpu).sum(), mb: rest.iter().map(|g| g.mb).sum(), io: rest.iter().map(|g| g.io).sum(), count: rest.iter().map(|g| g.count).sum(), lock: None });
    }
    Ok(Live { cpu: s.cpu, cores: s.cores, free_mb: s.free_mb, total_mb: s.total_mb, apps, others })
}
fn cores() -> f32 {
    std::thread::available_parallelism().map_or(1, |n| n.get()) as f32
}

/// Threads and parent of every process.
fn threads() -> HashMap<u32, (u32, u32)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    let mut m = HashMap::new();
    // SAFETY: the handle is checked and closed once; the entry carries its own size, as the call asks.
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return m;
        }
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(h, &mut e);
        while more != 0 {
            m.insert(e.th32ProcessID, (e.cntThreads, e.th32ParentProcessID));
            more = Process32NextW(h, &mut e);
        }
        CloseHandle(h);
    }
    m
}
/// The description in a program's own file, read once for each path.
fn title(path: &str) -> String {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    static SEEN: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    if !crate::win::on_this_pc(path) {
        return String::new();
    }
    let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = g.get_or_insert_with(HashMap::new);
    if let Some(t) = seen.get(path) {
        return t.clone();
    }
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    // SAFETY: the block is as large as Windows asked for; answers point into it and are copied before it is freed.
    let t = unsafe {
        let (p, n) = (w(path), GetFileVersionInfoSizeW(w(path).as_ptr(), std::ptr::null_mut()));
        let mut b = vec![0u32; (n as usize).div_ceil(4)];
        let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
        let read = n > 0 && GetFileVersionInfoW(p.as_ptr(), 0, n, b.as_mut_ptr().cast()) != 0;
        if read && VerQueryValueW(b.as_ptr().cast(), w(r"\VarFileInfo\Translation").as_ptr(), &mut at, &mut len) != 0 && len >= 4 {
            let l = at.cast::<u16>();
            let key = w(&format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", l.read_unaligned(), l.add(1).read_unaligned()));
            if VerQueryValueW(b.as_ptr().cast(), key.as_ptr(), &mut at, &mut len) != 0 && len > 1 {
                String::from_utf16_lossy(std::slice::from_raw_parts(at.cast::<u16>(), len as usize - 1)).trim_matches(['\0', ' ']).to_string()
            } else {
                String::new()
            }
        } else {
            String::new()
        }
    };
    seen.insert(path.to_string(), t.clone());
    t
}
pub fn list() -> Result<Vec<Item>, String> {
    let (cores, threads, gpu) = (cores(), threads(), crate::counters::last_gpu());
    with(|s| {
        let io = rates(s.processes().iter().map(|(pid, p)| ((pid.as_u32(), p.start_time()), io(p))).collect());
        let mut v: Vec<Item> = s
            .processes()
            .iter()
            .filter(|(pid, _)| pid.as_u32() != 0)
            .filter_map(|(pid, p)| {
                let (b, id) = (brief(s, *pid)?, pid.as_u32());
                let (threads, parent) = threads.get(&id).copied().unwrap_or_default();
                Some(Item {
                    pid: id,
                    started: b.started,
                    name: p.name().to_string_lossy().into_owned(),
                    title: p.exe().map(|e| title(&e.to_string_lossy())).unwrap_or_default(),
                    app: b.app,
                    cpu: p.cpu_usage() / cores,
                    gpu: gpu.get(&id).copied().unwrap_or(0.0),
                    mb: p.memory() as f64 / MB,
                    private_mb: p.virtual_memory() as f64 / MB,
                    io: io[&(id, b.started)],
                    threads,
                    parent,
                    lock: b.lock,
                })
            })
            .collect();
        v.sort_by(|a, b| b.mb.total_cmp(&a.mb));
        v
    })
}
fn handles(pid: u32) -> Option<u32> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetProcessHandleCount, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle is checked and closed once.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut n = 0;
        let ok = GetProcessHandleCount(h, &mut n) != 0;
        CloseHandle(h);
        ok.then_some(n)
    }
}
/// The command line is read only for the process that was opened, because it can hold private details.
pub fn detail(pid: u32, started: u64) -> Result<Detail, String> {
    let threads = threads().get(&pid).copied().unwrap_or_default();
    let id = Pid::from_u32(pid);
    let mut g = SYS.lock().unwrap_or_else(|e| e.into_inner());
    let s = g.as_mut().ok_or("Nothing has been read yet")?;
    s.refresh_processes_specifics(ProcessesToUpdate::Some(&[id]), false, ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet).with_memory().with_disk_usage());
    let p = s.process(id).filter(|p| p.start_time() == started).ok_or("This process has already ended")?;
    Ok(Detail {
        path: p.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default(),
        command: p.cmd().iter().map(|c| c.to_string_lossy()).collect::<Vec<_>>().join(" "),
        parent: s.process(Pid::from_u32(threads.1)).filter(|q| q.start_time() <= started).map(|q| format!("{} ({})", q.name().to_string_lossy(), threads.1)).unwrap_or_default(),
        started,
        threads: threads.0,
        handles: handles(pid),
        private_mb: p.virtual_memory() as f64 / MB,
        io_total: io(p) as f64,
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
                *m.entry(e.to_string_lossy().to_lowercase()).or_insert(0.0) += p.memory() as f64 / MB;
            }
        }
        m
    })
}

/// Opens exactly the process that was checked. The open handle keeps its number from being reused meanwhile.
pub fn checked(pid: u32, started: u64, rights: u32, act: impl FnOnce(windows_sys::Win32::Foundation::HANDLE) -> bool) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle is checked, used only while it is open and closed once; the out structs outlive the call.
    unsafe {
        let h = OpenProcess(rights | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return Err("Windows refused access to this process".into());
        }
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [c, x, k, u] = &mut t;
        let read = GetProcessTimes(h, c, x, k, u) != 0;
        let secs = (((t[0].dwHighDateTime as u64) << 32) | t[0].dwLowDateTime as u64) / 10_000_000;
        let same = read && secs.saturating_sub(11_644_473_600).abs_diff(started) <= 1;
        let done = same && act(h);
        CloseHandle(h);
        match (same, done) {
            (false, _) => Err("This process has already ended".into()),
            (_, false) => Err("Windows refused this step".into()),
            _ => Ok(()),
        }
    }
}
fn terminate(pid: u32, started: u64) -> Result<(), String> {
    use windows_sys::Win32::System::Threading::{TerminateProcess, PROCESS_TERMINATE};
    // SAFETY: the handle is open for as long as this runs.
    checked(pid, started, PROCESS_TERMINATE, |h| unsafe { TerminateProcess(h, 1) != 0 })
}

#[derive(serde::Deserialize, Serialize, Clone, Copy, PartialEq, Debug)]
pub struct Target {
    pid: u32,
    started: u64,
}
#[derive(Serialize)]
pub struct Ended {
    count: usize,
    /// Still running, because they need administrator rights.
    refused: Vec<Target>,
}
/// Numbers only, so nothing from outside can become part of the command. The start time is compared again there.
fn end_command(t: &[Target]) -> String {
    let list = t.iter().map(|t| format!("'{}:{}'", t.pid, t.started)).collect::<Vec<_>>().join(",");
    format!("foreach($x in @({list})){{$n=$x.Split(':');$p=Get-Process -Id $n[0] -ErrorAction SilentlyContinue;if($p -and [math]::Abs(([DateTimeOffset]$p.StartTime).ToUnixTimeSeconds()-[long]$n[1]) -le 2){{$p.Kill()}}}}")
}
fn running(t: &Target) -> Result<bool, String> {
    with(|s| s.process(Pid::from_u32(t.pid)).is_some_and(|p| p.start_time() == t.started))
}
/// Ends the processes of one program. Each is checked by number and start time, because Windows reuses numbers.
/// If any of them is protected, nothing is ended.
pub fn end(targets: &[Target], admin: bool) -> Result<Ended, String> {
    if targets.is_empty() || targets.len() > 200 {
        return Err("Nothing to end".into());
    }
    let (name, live) = with(|s| {
        let (mut name, mut live) = (None::<String>, vec![]);
        for t in targets {
            let id = Pid::from_u32(t.pid);
            let Some(p) = s.process(id).filter(|p| p.start_time() == t.started) else { continue };
            if let Some(l) = lock_of(s, id) {
                return Err(format!("Protected: {l}"));
            }
            let n = p.name().to_string_lossy().into_owned();
            if name.as_ref().is_some_and(|x| *x != n) {
                return Err("These processes belong to different programs".into());
            }
            name = Some(n);
            live.push(*t);
        }
        Ok((name.ok_or("This process has already ended")?, live))
    })??;
    if admin {
        crate::win::elevated(&end_command(&live))?;
    } else {
        for t in &live {
            // Closing the first process of a browser closes the others too, so "already gone" is fine.
            let _ = terminate(t.pid, t.started);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    let mut refused = vec![];
    for t in &live {
        if running(t)? {
            refused.push(*t);
        }
    }
    let count = live.len() - refused.len();
    if admin && !refused.is_empty() {
        return Err("Windows did not end it, even with permission".into());
    }
    if count > 0 {
        crate::history::add(if count == 1 { format!("Ended {name}") } else { format!("Ended {name}, {count} processes") }, vec![])?;
    }
    Ok(Ended { count, refused })
}

/// The process that draws the taskbar and the desktop.
fn shell() -> Option<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: a window that is gone by now only leaves the number at zero.
    unsafe {
        let w = GetShellWindow();
        if w.is_null() {
            return None;
        }
        GetWindowThreadProcessId(w, &mut pid);
    }
    (pid != 0).then_some(pid)
}
/// Windows' own Explorer, started by the person who uses this app.
fn is_explorer(exe: Option<&Path>, session: Option<u32>, mine: Option<u32>, windir: &Path) -> bool {
    mine.is_some() && session == mine && exe.is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(&windir.join("explorer.exe").to_string_lossy()))
}
/// Closes Explorer and waits until the taskbar is back. Windows brings it back by itself; if not, it is started here.
pub fn restart_explorer() -> Result<(), String> {
    let old = shell().ok_or("The taskbar is not running")?;
    let windir = crate::win::windir();
    let all: Vec<(u32, u64)> = with(|s| {
        let mine = s.process(Pid::from_u32(std::process::id())).and_then(|p| p.session_id()).map(|x| x.as_u32());
        s.processes().iter().filter(|(_, p)| is_explorer(p.exe(), p.session_id().map(|x| x.as_u32()), mine, &windir)).map(|(id, p)| (id.as_u32(), p.start_time())).collect()
    })?;
    let first = all.iter().find(|p| p.0 == old).ok_or("The taskbar belongs to another program")?;
    terminate(first.0, first.1)?;
    for p in all.iter().filter(|p| p.0 != old) {
        // Folder windows can live in a process of their own; one that is already gone is fine.
        let _ = terminate(p.0, p.1);
    }
    let back = |tries: u32| {
        (0..tries).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(250));
            shell().is_some_and(|p| p != old)
        })
    };
    if !back(24) && !crate::win::is_admin() {
        std::process::Command::new(windir.join("explorer.exe")).spawn().map_err(|e| format!("Explorer could not be started again: {e}"))?;
    }
    if shell().is_none_or(|p| p == old) && !back(40) {
        return Err("The taskbar has not come back yet. Press Ctrl+Shift+Esc, choose Run new task and enter explorer".into());
    }
    crate::history::add("Restarted Windows Explorer".into(), vec![]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_map_sums_everything() {
        let l = live(3).unwrap();
        let total: u32 = l.apps.iter().map(|g| g.count).sum();
        assert!(l.others == 0 || l.apps.last().unwrap().app == "Other programs");
        assert!(!l.cores.is_empty() && l.cores.iter().all(|c| (0.0..=100.5).contains(c)) && l.apps.iter().all(|g| g.io >= 0.0));
        assert!(total as usize >= l.apps.len() && l.total_mb >= l.free_mb && l.free_mb > 0.0);
    }
    #[test]
    fn opens_the_details_of_one_process() {
        let me = list().unwrap().into_iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(me.threads > 0);
        let d = detail(me.pid, me.started).unwrap();
        assert!(d.path.to_lowercase().ends_with(".exe"), "{}", d.path);
        // Wine answers none of these.
        if crate::win::windir().join("explorer.exe").metadata().is_ok_and(|m| m.len() > 1_000_000) {
            assert!(d.command.contains("engine") && d.handles.is_some() && d.private_mb > 0.0, "{} {:?} {}", d.command, d.handles, d.private_mb);
        }
        assert!(detail(me.pid, me.started + 9).is_err());
    }
    #[test]
    fn only_the_real_explorer_of_this_person_is_restarted() {
        let w = Path::new(r"C:\Windows");
        let x = |e: &str, s, m| is_explorer(Some(Path::new(e)), s, m, w);
        assert!(x(r"C:\WINDOWS\Explorer.EXE", Some(1), Some(1)));
        assert!(!x(r"C:\Users\a\explorer.exe", Some(1), Some(1)) && !x(r"C:\Windows\explorer.exe", Some(2), Some(1)));
        assert!(!x(r"C:\Windows\explorer.exe", None, None) && !is_explorer(None, Some(1), Some(1), w));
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
    #[ignore = "asks for administrator rights"]
    fn ends_with_permission_only_what_was_chosen() {
        if !crate::win::is_admin() {
            return;
        }
        let new = || std::process::Command::new(crate::win::windir().join(r"System32\ping.exe")).args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let (mut a, mut b, mut c) = (new(), new(), new());
        let of = |id: u32| Target { pid: id, started: list().unwrap().into_iter().find(|p| p.pid == id).unwrap().started };
        // Windows' own programs are protected here, so the elevated step is checked by itself.
        assert!(end(&[of(a.id())], true).err().unwrap().contains("Protected"));
        assert_eq!(crate::win::elevated(&end_command(&[of(a.id()), of(b.id()), Target { pid: c.id(), started: 5 }])), Ok(0));
        assert!(a.wait().is_ok() && b.wait().is_ok());
        assert!(c.try_wait().unwrap().is_none(), "a process with another start time was ended");
        c.kill().unwrap();
    }
    #[test]
    fn never_ends_itself_or_a_reused_pid() {
        let me = list().unwrap().into_iter().find(|p| p.pid == std::process::id()).unwrap();
        assert_eq!(me.lock, Some("This app"));
        let t = |started| [Target { pid: me.pid, started }];
        assert!(end(&t(me.started), false).is_err() && end(&t(me.started), true).is_err() && end(&[], false).is_err());
        assert!(end(&t(me.started + 1), false).err().unwrap().contains("already"));
        assert!(end_command(&t(5)).contains(&format!("@('{}:5')", me.pid)));
    }
}
