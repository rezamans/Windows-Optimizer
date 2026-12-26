use serde::Serialize;
use std::{fs,path::Path,time::{Duration,Instant,SystemTime}};
const AGE: Duration = Duration::from_secs(7*86400);
const MAX: u64 = 50_000;
#[derive(Serialize,Debug,Default)]
pub struct Scan { pub files:u64,pub bytes:u64,pub skipped:u64,pub limited:bool }
fn reparse(m:&fs::Metadata)->bool {
    #[cfg(windows)] { use std::os::windows::fs::MetadataExt; m.file_attributes() & 0x400 != 0 }
    #[cfg(not(windows))] { m.file_type().is_symlink() }
}
fn safe_ancestry(p:&Path)->bool {
    p.ancestors().filter(|x| !x.as_os_str().is_empty()).all(|x|fs::symlink_metadata(x).is_ok_and(|m| !reparse(&m)))
}
fn eligible(m:&fs::Metadata,now:SystemTime)->bool {
    m.is_file() && !reparse(m) && m.modified().ok().and_then(|t|now.duration_since(t).ok()).is_some_and(|age|age>=AGE)
}
pub fn scan(root:&Path)->Scan {
    let mut s = Scan::default();
    if !root.is_absolute() || !safe_ancestry(root) { s.skipped+=1;return s; }
    let start=Instant::now();let now=SystemTime::now();let mut visited=0u64;let mut pending=vec![root.to_path_buf()];
    while let Some(dir)=pending.pop() {
        if start.elapsed()>Duration::from_secs(10){s.limited=true;break}
        if !safe_ancestry(&dir){s.skipped+=1;continue}
        let Ok(entries)=fs::read_dir(dir) else {s.skipped+=1;continue};
        for entry in entries {
            visited+=1;
            if visited>MAX || start.elapsed()>Duration::from_secs(10){s.limited=true;return s}
            let Ok(entry)=entry else{s.skipped+=1;continue};
            let p=entry.path();let Ok(m)=fs::symlink_metadata(&p) else{s.skipped+=1;continue};
            if reparse(&m){s.skipped+=1;continue}
            if m.is_dir(){pending.push(p)}else if eligible(&m,now){s.files+=1;s.bytes=s.bytes.saturating_add(m.len())}
        }
    }
    s
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn rejects_relative_path(){let s=scan(Path::new("relative"));assert_eq!(s.files,0);assert_eq!(s.skipped,1);}
    #[test] fn recent_file_is_not_candidate(){
        let root=std::env::temp_dir().join(format!("optimizer-test-{}-{}",std::process::id(),SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let p=root.join("sample.txt");fs::write(&p,b"test").unwrap();
        let s=scan(&root);assert_eq!(s.files,0);assert!(p.exists());assert_eq!(fs::read(&p).unwrap(),b"test");
        fs::remove_file(p).unwrap();fs::remove_dir(root).unwrap();
    }
}
