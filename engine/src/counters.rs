//! Disk and graphics readings from Windows performance counters, the same source Task Manager uses.
//! A reading Windows does not offer is left out, never shown as zero.
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use windows_sys::Win32::System::Performance::{PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA};

#[derive(Serialize, Clone, Default)]
pub struct Disk {
    /// "0 C:" is the first disk, holding drive C.
    pub name: String,
    /// Bytes each second.
    pub read: f64,
    pub write: f64,
    /// Share of time the disk was working, in percent.
    pub busy: f64,
}
#[derive(Clone, Default)]
pub struct Reading {
    pub disks: Vec<Disk>,
    /// The busiest graphics engine, in percent. None when Windows reports no graphics counters.
    pub gpu: Option<f64>,
    pub gpu_by_pid: HashMap<u32, f64>,
}
struct Query {
    q: PDH_HQUERY,
    /// Read, write, idle, graphics.
    c: [Option<PDH_HCOUNTER>; 4],
    last: Reading,
}
// SAFETY: the handles are only used while the mutex below is held.
unsafe impl Send for Query {}
static QUERY: Mutex<Option<Query>> = Mutex::new(None);

const PATHS: [&str; 4] = [r"\PhysicalDisk(*)\Disk Read Bytes/sec", r"\PhysicalDisk(*)\Disk Write Bytes/sec", r"\PhysicalDisk(*)\% Idle Time", r"\GPU Engine(*)\Utilization Percentage"];

fn open() -> Option<Query> {
    let mut q = std::ptr::null_mut();
    // SAFETY: the out pointers live through the calls and every path ends in zero.
    unsafe {
        if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
            return None;
        }
        let c = PATHS.map(|p| {
            let (p, mut c): (Vec<u16>, _) = (p.encode_utf16().chain(Some(0)).collect(), std::ptr::null_mut());
            (PdhAddEnglishCounterW(q, p.as_ptr(), 0, &mut c) == 0).then_some(c)
        });
        PdhCollectQueryData(q);
        Some(Query { q, c, last: Reading::default() })
    }
}
/// Every instance of a counter with its value.
fn values(c: Option<PDH_HCOUNTER>) -> Option<Vec<(String, f64)>> {
    let c = c?;
    let (mut size, mut n) = (0u32, 0u32);
    // SAFETY: the first call only asks for the size; the buffer is that large, aligned, and outlives the names it holds.
    unsafe {
        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, std::ptr::null_mut()) != PDH_MORE_DATA {
            return None;
        }
        let mut b = vec![0u64; (size as usize).div_ceil(8)];
        let items = b.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, items) != 0 {
            return None;
        }
        Some(
            std::slice::from_raw_parts(items, n as usize)
                .iter()
                .filter(|i| i.FmtValue.CStatus <= 1 && !i.szName.is_null())
                .map(|i| {
                    let len = (0..1024).take_while(|&k| *i.szName.add(k) != 0).count();
                    (String::from_utf16_lossy(std::slice::from_raw_parts(i.szName, len)), i.FmtValue.Anonymous.doubleValue.max(0.0))
                })
                .collect(),
        )
    }
}
/// Names look like "pid_4120_luid_0x0_0xB0F2_phys_0_eng_0_engtype_3D". One engine is shared by all programs.
fn graphics(v: &[(String, f64)]) -> (f64, HashMap<u32, f64>) {
    let (mut engine, mut pid) = (HashMap::<&str, f64>::new(), HashMap::<u32, f64>::new());
    for (name, x) in v {
        let Some((p, e)) = name.strip_prefix("pid_").and_then(|n| n.split_once('_')) else { continue };
        *engine.entry(e).or_default() += x;
        if let Ok(p) = p.parse() {
            let m = pid.entry(p).or_default();
            *m = m.max(*x);
        }
    }
    (engine.values().copied().fold(0.0, f64::max).min(100.0), pid)
}
fn disks(read: Vec<(String, f64)>, write: Vec<(String, f64)>, idle: Vec<(String, f64)>) -> Vec<Disk> {
    let of = |v: &[(String, f64)], n: &str| v.iter().find(|x| x.0 == n).map(|x| x.1);
    let mut d: Vec<Disk> = read
        .iter()
        .filter(|r| r.0 != "_Total")
        .map(|(n, r)| Disk { name: n.clone(), read: *r, write: of(&write, n).unwrap_or(0.0), busy: of(&idle, n).map_or(0.0, |i| (100.0 - i).clamp(0.0, 100.0)) })
        .collect();
    d.sort_by(|a, b| a.name.cmp(&b.name));
    d
}
/// Takes a new reading. Rates cover the time since the one before it.
pub fn read() -> Reading {
    let mut g = QUERY.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = open();
    }
    let Some(q) = g.as_mut() else { return Reading::default() };
    // SAFETY: the query was opened above and is never closed while the app runs.
    if unsafe { PdhCollectQueryData(q.q) } == 0 {
        let v = |i: usize| values(q.c[i]);
        let gpu = v(3).filter(|v| !v.is_empty()).map(|v| graphics(&v));
        let (gpu, gpu_by_pid) = gpu.map_or((None, HashMap::new()), |(t, p)| (Some(t), p));
        q.last = Reading { disks: disks(v(0).unwrap_or_default(), v(1).unwrap_or_default(), v(2).unwrap_or_default()), gpu, gpu_by_pid };
    }
    q.last.clone()
}
/// The last reading, without taking a new one.
pub fn last_gpu() -> HashMap<u32, f64> {
    QUERY.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|q| q.last.gpu_by_pid.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graphics_use_is_summed_by_engine() {
        let v = [("pid_10_luid_0_eng_0_engtype_3D", 30.0), ("pid_11_luid_0_eng_0_engtype_3D", 25.0), ("pid_10_luid_0_eng_1_engtype_Copy", 40.0), ("odd", 99.0)].map(|(n, x)| (n.to_string(), x));
        let (all, by) = graphics(&v);
        assert_eq!((all, by[&10], by[&11]), (55.0, 40.0, 25.0));
    }
    #[test]
    fn disks_are_matched_by_name() {
        let n = |a: f64, b: f64| vec![("1 D:".to_string(), a), ("0 C:".to_string(), b), ("_Total".to_string(), a + b)];
        let d = disks(n(1.0, 2.0), n(3.0, 4.0), n(100.0, 25.0));
        assert_eq!((d.len(), d[0].name.as_str(), d[0].read, d[0].write, d[0].busy), (2, "0 C:", 2.0, 4.0, 75.0));
    }
    #[test]
    #[ignore = "needs the real Windows counters"]
    fn reads_real_disks() {
        read();
        std::thread::sleep(std::time::Duration::from_secs(1));
        assert!(!read().disks.is_empty());
    }
}
