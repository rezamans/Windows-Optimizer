use serde::Serialize;
use std::time::{Duration, Instant};
use sysinfo::{Disks, Networks, ProcessesToUpdate, System};

#[derive(Serialize)]
pub struct Sample {
    pub cpu: Option<f32>, pub memory: u64, pub total_memory: u64,
    pub disks: Vec<Disk>, pub network_bps: Option<f64>, pub processor: String, pub os: String,
}
#[derive(Serialize)]
pub struct Disk { pub mount: String, pub total: u64, pub free: u64 }
#[derive(Serialize)]
pub struct ProcessRow { pub pid: u32, pub name: String, pub memory: u64, pub cpu: f32, pub start: u64 }

pub struct Collector { sys: System, nets: Networks, last: Instant, last_processes: Option<Instant> }
impl Collector {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        Self { sys, nets: Networks::new_with_refreshed_list(), last: Instant::now(), last_processes: None }
    }
    pub fn sample(&mut self) -> Sample {
        let elapsed = self.last.elapsed();
        let ready = elapsed >= Duration::from_millis(300);
        let mut net = None;
        if ready {
            self.sys.refresh_cpu_usage();
            self.nets.refresh(true);
            net = Some(self.nets.iter().map(|(_, n)| n.received().saturating_add(n.transmitted()) as f64).sum::<f64>() * 8.0 / elapsed.as_secs_f64());
            self.last = Instant::now();
        }
        self.sys.refresh_memory();
        let disks = Disks::new_with_refreshed_list().iter().filter(|d| d.total_space() > 0)
            .map(|d| Disk { mount: d.mount_point().to_string_lossy().into_owned(), total: d.total_space(), free: d.available_space() }).collect();
        Sample {
            cpu: if ready { Some(self.sys.global_cpu_usage()) } else { None },
            memory:self.sys.used_memory(), total_memory:self.sys.total_memory(), disks, network_bps:net,
            processor:self.sys.cpus().first().map(|x|x.brand().to_owned()).unwrap_or_default(),
            os:System::long_os_version().unwrap_or_default()
        }
    }
    pub fn processes(&mut self) -> Vec<ProcessRow> {
        self.sys.refresh_processes(ProcessesToUpdate::All,true);
        if self.last_processes.is_none() {
            std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
            self.sys.refresh_processes(ProcessesToUpdate::All,true);
        }
        self.last_processes = Some(Instant::now());
        let mut rows: Vec<_> = self.sys.processes().iter().map(|(pid,p)|ProcessRow {
            pid:pid.as_u32(),name:p.name().to_string_lossy().into_owned(),memory:p.memory(),cpu:p.cpu_usage(),start:p.start_time()
        }).collect();
        rows.sort_by(|a,b|b.memory.cmp(&a.memory)); rows
    }
}
