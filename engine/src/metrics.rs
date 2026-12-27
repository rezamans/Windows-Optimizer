//! Live readings, and the before/after measurement used by Optimize.
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sysinfo::{Networks, System};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    cpu: f32,
    mem: f64,
    mem_used: f64,
    mem_total: f64,
    disk: f64,
    disk_free: u64,
    net: f64,
    /// Bytes each second on the busiest adapter.
    down: f64,
    up: f64,
    /// Bytes each second, all disks together.
    read: f64,
    write: f64,
    disks: Vec<crate::counters::Disk>,
    gpu: Option<f64>,
    cores: Vec<f32>,
    /// Seconds since Windows started.
    uptime: u64,
}

struct Live {
    sys: System,
    nets: Networks,
    at: Instant,
}
static LIVE: Mutex<Option<Live>> = Mutex::new(None);
const GB: f64 = 1_073_741_824.0;
fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Free and total bytes of the drive Windows is on.
fn system_drive() -> Result<(u64, u64), String> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path: Vec<u16> = crate::win::windir().to_string_lossy().encode_utf16().chain(Some(0)).collect();
    let (mut free, mut size) = (0u64, 0u64);
    // SAFETY: the path is null-terminated and the out pointers live through the call.
    let ok = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, &mut size, std::ptr::null_mut()) };
    if ok != 0 && size > 0 { Ok((free, size)) } else { Err("The Windows drive could not be read".into()) }
}

pub fn read() -> Result<Metrics, String> {
    let mut guard = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        let mut sys = System::new().map_err(|e| e.to_string())?;
        sys.refresh_cpu_usage();
        *guard = Some(Live { sys, nets: Networks::new_with_refreshed_list().map_err(|e| e.to_string())?, at: Instant::now() });
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    }
    let l = guard.as_mut().expect("set above");
    l.sys.refresh_cpu_usage();
    l.sys.refresh_memory();
    l.nets.refresh(true);
    let secs = l.at.elapsed().as_secs_f64().max(0.1);
    l.at = Instant::now();
    // The busiest adapter, not the sum: VPN and virtual adapters repeat the same traffic.
    let (down, up) = l.nets.values().map(|n| (n.received(), n.transmitted())).max_by_key(|n| n.0 + n.1).unwrap_or((0, 0));
    let c = crate::counters::read();
    let (used, total) = (l.sys.used_memory() as f64, l.sys.total_memory() as f64);
    if total == 0.0 {
        return Err("Windows did not report the memory size".into());
    }
    let (free, size) = system_drive()?;
    Ok(Metrics {
        cpu: l.sys.global_cpu_usage(),
        mem: used / total * 100.0,
        mem_used: round1(used / GB),
        mem_total: round1(total / GB),
        disk: 100.0 - free as f64 / size as f64 * 100.0,
        disk_free: (free as f64 / GB).round() as u64,
        net: (down + up) as f64 * 8.0 / 1e6 / secs,
        down: down as f64 / secs,
        up: up as f64 / secs,
        read: c.disks.iter().map(|d| d.read).sum(),
        write: c.disks.iter().map(|d| d.write).sum(),
        disks: c.disks,
        gpu: c.gpu,
        cores: l.sys.cpus().iter().map(|c| c.usage()).collect(),
        uptime: System::uptime().unwrap_or(0),
    })
}

#[derive(Serialize, Debug)]
pub struct Change {
    name: &'static str,
    before: String,
    after: String,
    pub real: bool,
}
pub struct Baseline {
    cpu: Vec<f64>,
    mem: Vec<f64>,
}

/// Eight one-second readings, so normal jitter can be told apart from a real change.
pub fn baseline() -> Result<Baseline, String> {
    let mut s = System::new().map_err(|e| e.to_string())?;
    s.refresh_cpu_usage();
    let mut b = Baseline { cpu: vec![], mem: vec![] };
    for _ in 0..8 {
        std::thread::sleep(Duration::from_secs(1));
        s.refresh_cpu_usage();
        s.refresh_memory();
        b.cpu.push(s.global_cpu_usage() as f64);
        b.mem.push(s.used_memory() as f64 / GB);
    }
    Ok(b)
}

fn stats(v: &[f64]) -> (f64, f64) {
    let m = v.iter().sum::<f64>() / v.len() as f64;
    (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt())
}

/// "Real" needs a drop that is both useful in size and well outside the jitter of the readings.
fn improved(a: &[f64], b: &[f64], least: f64) -> bool {
    let ((ma, sa), (mb, sb)) = (stats(a), stats(b));
    ma - mb > least.max(2.0 * (sa + sb))
}

pub fn compare(a: &Baseline, b: &Baseline) -> Vec<Change> {
    let m = |v: &[f64]| stats(v).0;
    vec![
        Change { name: "Background CPU use", before: format!("{:.1}%", m(&a.cpu)), after: format!("{:.1}%", m(&b.cpu)), real: improved(&a.cpu, &b.cpu, 2.0) },
        Change { name: "Memory in use", before: format!("{:.1} GB", m(&a.mem)), after: format!("{:.1} GB", m(&b.mem)), real: improved(&a.mem, &b.mem, 0.3) },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jitter_is_not_an_improvement() {
        assert!(!improved(&[9.0, 3.0, 12.0, 4.0], &[5.0, 2.0, 8.0, 3.0], 2.0));
        assert!(!improved(&[5.0, 5.1, 5.0, 5.1], &[4.5, 4.6, 4.5, 4.6], 2.0));
        assert!(improved(&[9.0, 9.1, 9.0, 9.1], &[4.0, 4.1, 4.0, 4.1], 2.0));
        assert!(!improved(&[4.0, 4.0], &[9.0, 9.0], 2.0));
    }
    #[test]
    fn live_readings_are_plausible() {
        let m = read().unwrap();
        assert!((0.0..=100.0).contains(&m.mem) && (0.0..=100.0).contains(&m.disk) && (0.0..=100.0).contains(&m.cpu));
    }
    #[test]
    #[ignore = "downloads about 60 MB to compare the network reading with a known size"]
    fn network_reading_matches_a_real_download() {
        const FROM: [&str; 2] = ["https://github.com/git-for-windows/git/releases/download/v2.47.1.windows.1/PortableGit-2.47.1-64-bit.7z.exe", "https://ash-speed.hetzner.com/100MB.bin"];
        read().unwrap();
        let get = |u: &str| crate::win::system32("curl.exe", &["-sS", "-f", "-L", "-o", "NUL", "-w", "%{size_download}", u]).map(|o| String::from_utf8_lossy(&o).trim().parse::<f64>().unwrap_or(0.0));
        let run = std::thread::spawn(move || get(FROM[0]).or_else(|_| get(FROM[1])));
        let (mut seen, mut at) = (0.0, Instant::now());
        for _ in 0..180 {
            let done = run.is_finished();
            std::thread::sleep(Duration::from_millis(500));
            let m = read().unwrap();
            seen += m.down * at.elapsed().as_secs_f64();
            at = Instant::now();
            if done {
                break;
            }
        }
        let size = run.join().unwrap().expect("the download failed, so nothing was compared");
        println!("NETWORK CHECK: downloaded {:.1} MB, the app counted {:.1} MB", size / 1e6, seen / 1e6);
        assert!(size > 2e7 && (0.97..1.25).contains(&(seen / size)), "{size} {seen}");
    }
}
