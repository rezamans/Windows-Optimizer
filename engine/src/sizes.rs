//! How much room each folder takes. Reads names and sizes only, never the content of a file, and changes nothing.
use serde::Serialize;
use std::collections::BinaryHeap;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Instant;

/// A folder whose list would have to be fetched first.
const AWAY_FOLDER: u32 = 0x40000;
/// Offline, or fetched when opened: the file is in the cloud and takes no room here.
const AWAY: u32 = 0x1000 | 0x40000 | 0x400000;
const MOST: usize = 200;

#[derive(Default)]
struct Folder {
    name: String,
    parent: u32,
    children: Vec<u32>,
    own: u64,
    own_files: u32,
    bytes: u64,
    files: u32,
    locked: bool,
}
#[derive(Default)]
struct Work {
    folders: Vec<Folder>,
    waiting: Vec<(u32, PathBuf)>,
    busy: usize,
    biggest: BinaryHeap<std::cmp::Reverse<(u64, u32, String)>>,
    done: bool,
    seconds: u64,
}
struct Scan {
    root: PathBuf,
    work: Mutex<Work>,
    wake: Condvar,
    stop: AtomicBool,
    bytes: AtomicU64,
    files: AtomicU64,
}
static NOW: Mutex<Option<Arc<Scan>>> = Mutex::new(None);
fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
#[derive(Serialize)]
pub struct State {
    root: String,
    done: bool,
    stopped: bool,
    files: u64,
    bytes: u64,
    folders: usize,
    seconds: u64,
}
#[derive(Serialize, Debug)]
pub struct Item {
    /// The folder's number, or that of the folder a file is in.
    id: u32,
    name: String,
    bytes: u64,
    files: u32,
    folder: bool,
    locked: bool,
    /// Where a file is, in the list of the largest files.
    path: String,
}
#[derive(Serialize)]
pub struct View {
    path: String,
    /// From the start of the scan to this folder.
    way: Vec<(u32, String)>,
    bytes: u64,
    files: u32,
    items: Vec<Item>,
    /// Folders in the whole scan that could not be opened.
    locked: usize,
}
struct Read {
    folders: Vec<(String, PathBuf)>,
    files: Vec<(String, u64)>,
    locked: bool,
}
/// Windows gives sizes together with the names, so no file is opened. Links are left out, so nothing counts twice
/// and a loop cannot happen.
fn read(p: &Path) -> Read {
    let mut r = Read { folders: vec![], files: vec![], locked: false };
    let Ok(list) = std::fs::read_dir(p) else {
        r.locked = true;
        return r;
    };
    for f in list.flatten() {
        let Ok(m) = f.metadata() else { continue };
        let (a, name) = (m.file_attributes(), f.file_name().to_string_lossy().into_owned());
        if a & 0x10 != 0 {
            // OneDrive folders are marked like links too, but Rust counts only real links here.
            if a & AWAY_FOLDER == 0 && f.file_type().is_ok_and(|t| !t.is_symlink()) {
                r.folders.push((name, f.path()));
            }
        } else {
            r.files.push((name, if a & AWAY != 0 { 0 } else { m.len() }));
        }
    }
    r
}
impl Scan {
    fn worker(&self) {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        // Windows then gives the drive and the processor to everything else first.
        // SAFETY: changes only this thread, which ends with the scan.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
        loop {
            let batch = {
                let mut w = hold(&self.work);
                loop {
                    if self.stop.load(Relaxed) {
                        return;
                    }
                    if !w.waiting.is_empty() {
                        // A share of what waits, so the others are not left without work.
                        let at = w.waiting.len() - (w.waiting.len() / 8 + 1).min(32);
                        w.busy += 1;
                        break w.waiting.split_off(at);
                    }
                    if w.busy == 0 {
                        return;
                    }
                    w = self.wake.wait(w).unwrap_or_else(|e| e.into_inner());
                }
            };
            let mut done = vec![];
            for (id, path) in batch {
                if self.stop.load(Relaxed) {
                    break;
                }
                let r = read(&path);
                let own: u64 = r.files.iter().map(|f| f.1).sum();
                self.bytes.fetch_add(own, Relaxed);
                self.files.fetch_add(r.files.len() as u64, Relaxed);
                done.push((id, r, own));
            }
            let mut w = hold(&self.work);
            for (id, r, own) in done {
                let own_files = r.files.len() as u32;
                for (name, path) in r.folders {
                    let n = w.folders.len() as u32;
                    w.folders.push(Folder { name, parent: id, ..Default::default() });
                    w.folders[id as usize].children.push(n);
                    w.waiting.push((n, path));
                }
                for (name, bytes) in r.files {
                    if w.biggest.len() < MOST || w.biggest.peek().is_some_and(|b| b.0 .0 < bytes) {
                        w.biggest.push(std::cmp::Reverse((bytes, id, name)));
                        if w.biggest.len() > MOST {
                            w.biggest.pop();
                        }
                    }
                }
                let f = &mut w.folders[id as usize];
                (f.own, f.own_files, f.locked) = (own, own_files, r.locked);
            }
            w.busy -= 1;
            drop(w);
            self.wake.notify_all();
        }
    }
    fn run(&self) {
        let start = Instant::now();
        let n = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4);
        std::thread::scope(|s| {
            for _ in 0..n {
                s.spawn(|| self.worker());
            }
        });
        let mut w = hold(&self.work);
        // A folder always comes after the one it is in, so one pass from the end adds everything up.
        for i in (0..w.folders.len()).rev() {
            let f = &mut w.folders[i];
            f.bytes += f.own;
            f.files += f.own_files;
            let (b, c, p) = (f.bytes, f.files, f.parent as usize);
            if i > 0 {
                w.folders[p].bytes += b;
                w.folders[p].files += c;
            }
        }
        w.waiting = vec![];
        w.seconds = start.elapsed().as_secs();
        w.done = true;
    }
    fn path(&self, w: &Work, mut id: u32) -> PathBuf {
        let mut parts = vec![];
        while id != 0 {
            let f = &w.folders[id as usize];
            parts.push(f.name.as_str());
            id = f.parent;
        }
        let mut p = self.root.clone();
        p.extend(parts.iter().rev());
        p
    }
}
fn root_of(path: &str) -> Result<PathBuf, String> {
    let b = path.as_bytes();
    let drive = b.len() == 3 && b[0].is_ascii_alphabetic() && &b[1..] == b":\\";
    let p = PathBuf::from(path);
    if !(drive || crate::win::on_this_pc(path)) || !p.is_dir() {
        return Err("Choose a drive or a folder on this PC".into());
    }
    Ok(p)
}
pub fn start(path: &str) -> Result<(), String> {
    let root = root_of(path)?;
    let work = Work { folders: vec![Folder::default()], waiting: vec![(0, root.clone())], ..Default::default() };
    let s = Arc::new(Scan { root, work: Mutex::new(work), wake: Condvar::new(), stop: AtomicBool::new(false), bytes: AtomicU64::new(0), files: AtomicU64::new(0) });
    if let Some(old) = hold(&NOW).replace(s.clone()) {
        old.stop.store(true, Relaxed);
        old.wake.notify_all();
    }
    std::thread::spawn(move || s.run());
    Ok(())
}
pub fn stop() {
    if let Some(s) = hold(&NOW).as_ref() {
        // Under the lock, so a worker that is about to wait does not miss it.
        let _w = hold(&s.work);
        s.stop.store(true, Relaxed);
        s.wake.notify_all();
    }
}
/// None until a scan was started.
pub fn state() -> Option<State> {
    let s = hold(&NOW).clone()?;
    let w = hold(&s.work);
    Some(State { root: s.root.to_string_lossy().into_owned(), done: w.done, stopped: s.stop.load(Relaxed), files: s.files.load(Relaxed), bytes: s.bytes.load(Relaxed), folders: w.folders.len(), seconds: w.seconds })
}
fn finished() -> Result<Arc<Scan>, String> {
    let s = hold(&NOW).clone().ok_or("Nothing was scanned yet")?;
    let done = hold(&s.work).done;
    if done { Ok(s) } else { Err("The scan is still running".into()) }
}
/// What is in one folder, largest first.
pub fn view(id: u32) -> Result<View, String> {
    let s = finished()?;
    let w = hold(&s.work);
    let f = w.folders.get(id as usize).ok_or("Unknown folder")?;
    let path = s.path(&w, id);
    let mut items: Vec<Item> = f.children.iter().map(|c| (*c, &w.folders[*c as usize])).map(|(c, x)| Item { id: c, name: x.name.clone(), bytes: x.bytes, files: x.files, folder: true, locked: x.locked, path: String::new() }).collect();
    items.extend(read(&path).files.into_iter().map(|(name, bytes)| Item { id, name, bytes, files: 1, folder: false, locked: false, path: String::new() }));
    items.sort_by_key(|x| std::cmp::Reverse(x.bytes));
    items.truncate(1000);
    let mut way = vec![];
    let mut i = id;
    while i != 0 {
        way.push((i, w.folders[i as usize].name.clone()));
        i = w.folders[i as usize].parent;
    }
    way.push((0, s.root.to_string_lossy().into_owned()));
    way.reverse();
    Ok(View { path: path.to_string_lossy().into_owned(), way, bytes: f.bytes, files: f.files, items, locked: w.folders.iter().filter(|f| f.locked).count() })
}
pub fn biggest() -> Result<Vec<Item>, String> {
    let s = finished()?;
    let w = hold(&s.work);
    let mut v: Vec<_> = w.biggest.iter().map(|b| &b.0).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    Ok(v.into_iter().map(|(bytes, id, name)| Item { id: *id, name: name.clone(), bytes: *bytes, files: 1, folder: false, locked: false, path: s.path(&w, *id).to_string_lossy().into_owned() }).collect())
}
/// Shows a folder, or a file inside it, in Explorer. Deleting is done there, where the Recycle Bin is.
pub fn show(id: u32, file: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let s = finished()?;
    let mut p = {
        let w = hold(&s.work);
        w.folders.get(id as usize).ok_or("Unknown folder")?;
        s.path(&w, id)
    };
    if !file.is_empty() {
        if file.contains(['\\', '/', ':', '"']) {
            return Err("Unknown file".into());
        }
        p.push(file);
    }
    let t = p.to_string_lossy().into_owned();
    if t.contains('"') || !p.exists() {
        return Err("It is no longer there. Scan again".into());
    }
    let explorer = crate::win::windir().join("explorer.exe");
    let arg = if file.is_empty() { format!("\"{t}\"") } else { format!("/select,\"{t}\"") };
    std::process::Command::new(explorer).raw_arg(arg).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    // One test, because the scan is shared by the whole app.
    #[test]
    fn adds_up_every_folder_and_leaves_links_out() {
        let t = std::env::temp_dir().join("wo-sizes-test");
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join(r"a\b")).unwrap();
        std::fs::create_dir_all(t.join("empty")).unwrap();
        for (f, n) in [("top.bin", 10), (r"a\one.bin", 100), (r"a\b\two.bin", 1000), (r"a\b\three.bin", 5)] {
            std::fs::write(t.join(f), vec![0; n]).unwrap();
        }
        // A link back to the start would never end if it were followed.
        let link = crate::win::system32("cmd.exe", &["/c", "mklink", "/J", &t.join(r"a\loop").to_string_lossy(), &t.to_string_lossy()]).is_ok();
        println!("link made: {link}");
        assert!(["", "C:", r"\\server\x", r"C:\no such folder", "x"].iter().all(|p| start(p).is_err()));
        start(&t.to_string_lossy()).unwrap();
        for _ in 0..500 {
            if state().unwrap().done {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let s = state().unwrap();
        assert_eq!((s.done, s.bytes, s.files, s.folders), (true, 1115, 4, 4));
        let v = view(0).unwrap();
        assert_eq!((v.bytes, v.files, v.locked), (1115, 4, 0));
        assert_eq!(v.items.iter().map(|i| (i.name.as_str(), i.bytes, i.folder)).collect::<Vec<_>>(), [("a", 1105, true), ("top.bin", 10, false), ("empty", 0, true)]);
        let a = view(v.items[0].id).unwrap();
        assert_eq!((a.items[0].name.as_str(), a.items[0].bytes, a.way.len()), ("b", 1005, 2));
        let b = biggest().unwrap();
        assert_eq!((b[0].name.as_str(), b.len()), ("two.bin", 4));
        assert!(b[0].path.ends_with(r"a\b") && view(99).is_err() && show(0, r"..\x").is_err() && show(99, "").is_err());
        std::fs::remove_dir_all(&t).unwrap();
        start(&std::env::temp_dir().to_string_lossy()).unwrap();
        stop();
        for _ in 0..500 {
            if state().unwrap().done {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let s = state().unwrap();
        assert!(s.done && s.stopped);
    }
    #[test]
    #[ignore = "reads the whole Windows folder; CI runs it"]
    fn a_large_folder_is_quick() {
        let s = Scan { root: crate::win::windir(), work: Mutex::new(Work { folders: vec![Folder::default()], waiting: vec![(0, crate::win::windir())], ..Default::default() }), wake: Condvar::new(), stop: AtomicBool::new(false), bytes: AtomicU64::new(0), files: AtomicU64::new(0) };
        let t = Instant::now();
        s.run();
        let w = hold(&s.work);
        println!("{} files, {} folders, {} GB in {:?}, locked {}", w.folders[0].files, w.folders.len(), w.folders[0].bytes >> 30, t.elapsed(), w.folders.iter().filter(|f| f.locked).count());
        assert!(w.folders[0].files > 10_000 && w.folders[0].bytes == s.bytes.load(Relaxed) && t.elapsed().as_secs() < 180);
    }
}
