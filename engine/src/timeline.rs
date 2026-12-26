//! What was busy in the last hour, and programs whose memory keeps growing.
//! Kept in memory while the app is open and gone when it closes. Nothing is written to disk.
use crate::procs;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(5);
const POINTS: usize = 720; // one hour
const MINUTES: usize = 60;

#[derive(Serialize, Clone)]
pub struct Busy {
    app: String,
    cpu: f32,
    mb: f64,
}
#[derive(Serialize, Clone)]
pub struct Point {
    /// Milliseconds since 1970.
    t: u64,
    cpu: f32,
    mem: f64,
    top: Vec<Busy>,
}
#[derive(Serialize)]
pub struct Growing {
    #[serde(flatten)]
    by: procs::Brief,
    from: f64,
    to: f64,
    minutes: usize,
}
#[derive(Serialize)]
pub struct Timeline {
    points: Vec<Point>,
    growing: Vec<Growing>,
}

type Key = (u32, u64); // process number and start time, since numbers are reused
#[derive(Default)]
struct Log {
    points: VecDeque<Point>,
    memory: HashMap<Key, VecDeque<f64>>,
}
static LOG: Mutex<Option<Log>> = Mutex::new(None);

/// Sums each program's processes, then keeps the five busiest and the three largest.
fn top(all: &[procs::Usage]) -> Vec<Busy> {
    let mut m: HashMap<&str, Busy> = HashMap::new();
    for p in all {
        let b = m.entry(&p.by.app).or_insert_with(|| Busy { app: p.by.app.clone(), cpu: 0.0, mb: 0.0 });
        b.cpu += p.cpu;
        b.mb += p.mb;
    }
    let mut v: Vec<Busy> = m.into_values().collect();
    v.sort_by(|a, b| b.mb.total_cmp(&a.mb));
    let big: Vec<String> = v.iter().take(3).map(|b| b.app.clone()).collect();
    v.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.mb.total_cmp(&a.mb)));
    v.into_iter().enumerate().filter(|(i, b)| *i < 5 || big.contains(&b.app)).map(|(_, b)| b).collect()
}

/// One reading a minute. Growth counts only if it is large, lasts a quarter of an hour, and every part is higher than the one before.
fn grows(v: &[f64]) -> bool {
    if v.len() < 15 {
        return false;
    }
    let part = v.len() / 5;
    let mean: Vec<f64> = (0..5).map(|i| v[i * part..(i + 1) * part].iter().sum::<f64>() / part as f64).collect();
    mean.windows(2).all(|w| w[1] > w[0] * 1.02) && mean[4] - mean[0] > 150.0 && mean[4] > mean[0] * 1.3
}

impl Log {
    fn add(&mut self, s: &procs::Snapshot, t: u64, minute: bool) {
        if self.points.len() == POINTS {
            self.points.pop_front();
        }
        self.points.push_back(Point { t, cpu: s.cpu, mem: s.mem, top: top(&s.all) });
        if !minute {
            return;
        }
        let alive: HashSet<Key> = s.all.iter().map(|p| (p.by.pid, p.by.started)).collect();
        self.memory.retain(|k, _| alive.contains(k));
        for p in &s.all {
            let v = self.memory.entry((p.by.pid, p.by.started)).or_default();
            if v.len() == MINUTES {
                v.pop_front();
            }
            v.push_back(p.private_mb);
        }
    }
}

/// Starts the recorder. Called once, when the app opens.
pub fn start() {
    std::thread::spawn(|| {
        let mut last: Option<Instant> = None;
        loop {
            if let Ok(s) = procs::snapshot() {
                let minute = last.is_none_or(|l| l.elapsed() >= Duration::from_secs(60));
                if minute {
                    last = Some(Instant::now());
                }
                let t = crate::win::unix().as_millis() as u64;
                LOG.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().add(&s, t, minute);
            }
            std::thread::sleep(EVERY);
        }
    });
}

pub fn get() -> Result<Timeline, String> {
    let names = procs::briefs()?;
    let g = LOG.lock().unwrap_or_else(|e| e.into_inner());
    let Some(log) = g.as_ref() else { return Ok(Timeline { points: vec![], growing: vec![] }) };
    let mut growing: Vec<Growing> = log
        .memory
        .iter()
        .filter_map(|((pid, started), v)| {
            let by = names.get(pid).filter(|b| b.started == *started)?.clone();
            let v: Vec<f64> = v.iter().copied().collect();
            grows(&v).then(|| Growing { by, from: v[0], to: v[v.len() - 1], minutes: v.len() - 1 })
        })
        .collect();
    growing.sort_by(|a, b| (b.to - b.from).total_cmp(&(a.to - a.from)));
    Ok(Timeline { points: log.points.iter().cloned().collect(), growing })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_steady_growth_counts() {
        let v = |f: fn(f64) -> f64| (0..30).map(|i| f(i as f64)).collect::<Vec<_>>();
        assert!(grows(&v(|i| 300.0 + i * 20.0)));
        assert!(!grows(&v(|i| 300.0 + i * 1.0)), "too little");
        assert!(!grows(&v(|i| if i < 15.0 { 300.0 } else { 900.0 })), "one jump, then flat");
        assert!(!grows(&v(|i| 500.0 + (i % 10.0) * 60.0)), "up and down");
        assert!(!grows(&v(|i| 300.0 + i * 20.0)[..14]), "too short");
    }
    #[test]
    fn keeps_one_hour_and_forgets_ended_programs() {
        let mut l = Log::default();
        let s = |pid| procs::Snapshot::sample(pid);
        for i in 0..POINTS as u64 + 10 {
            l.add(&s(1), i, i % 12 == 0);
        }
        assert_eq!((l.points.len(), l.points[0].t), (POINTS, 10));
        assert_eq!(l.memory.len(), 1);
        l.add(&s(2), 9999, true);
        assert!(l.memory.contains_key(&(2, 1)) && l.memory.len() == 1);
    }
    #[test]
    fn records_this_pc() {
        let mut l = Log::default();
        l.add(&procs::snapshot().unwrap(), 1, true);
        assert!(!l.points[0].top.is_empty() && (0.0..=100.0).contains(&l.points[0].mem));
    }
}
