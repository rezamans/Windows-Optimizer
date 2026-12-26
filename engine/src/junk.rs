//! Cleanup of the user's own temporary files. Links and cloud files are never followed or deleted.
use serde::Serialize;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const REPARSE: u32 = 0x400;
const DAY: Duration = Duration::from_secs(86_400);

#[derive(Serialize)]
pub struct Item {
    id: &'static str,
    name: &'static str,
    note: String,
    mb: f64,
    on: bool,
}
#[derive(Serialize)]
pub struct Cleaned {
    pub mb: f64,
    pub skipped: u64,
}
#[derive(Default)]
struct Tally {
    bytes: u64,
    skipped: u64,
}

fn local() -> Result<PathBuf, String> {
    let p = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    fs::canonicalize(p).map_err(|e| e.to_string())
}
/// Accepts a folder only if its real location is strictly inside %LOCALAPPDATA%.
fn inside(root: &Path, p: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(p).ok()?;
    (real != root && real.starts_with(root)).then_some(real)
}

const CHROMIUM: &[(&str, &str, &str)] = &[("Chrome", "chrome.exe", r"Google\Chrome\User Data"), ("Edge", "msedge.exe", r"Microsoft\Edge\User Data"), ("Brave", "brave.exe", r"BraveSoftware\Brave-Browser\User Data")];

/// Cache folders of closed browsers, and the names of the open ones that are skipped.
fn browsers(root: &Path, running: &[String]) -> (Vec<PathBuf>, Vec<&'static str>) {
    let (mut dirs, mut open) = (vec![], vec![]);
    let subs = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>();
    let mut add = |label, exe: &str, found: Vec<PathBuf>| {
        if found.is_empty() {
        } else if running.iter().any(|r| r.eq_ignore_ascii_case(exe)) {
            open.push(label)
        } else {
            dirs.extend(found.iter().filter_map(|p| inside(root, p)))
        }
    };
    for (label, exe, path) in CHROMIUM {
        let found = subs(root.join(path)).iter().flat_map(|p| [r"Cache\Cache_Data", r"Code Cache", "GPUCache"].map(|c| p.join(c))).filter(|p| p.is_dir()).collect();
        add(*label, exe, found);
    }
    let ff = subs(root.join(r"Mozilla\Firefox\Profiles")).iter().map(|p| p.join("cache2")).filter(|p| p.is_dir()).collect();
    add("Firefox", "firefox.exe", ff);
    (dirs, open)
}

fn folders(id: &str, root: &Path, running: &[String]) -> Vec<(PathBuf, Duration)> {
    match id {
        "temp" => inside(root, &std::env::temp_dir()).map(|p| (p, DAY)).into_iter().collect(),
        "browser" => browsers(root, running).0.into_iter().map(|p| (p, Duration::ZERO)).collect(),
        "dump" => ["CrashDumps", r"Microsoft\Windows\WER\ReportArchive"].iter().filter_map(|p| inside(root, &root.join(p))).map(|p| (p, Duration::ZERO)).collect(),
        _ => vec![],
    }
}

fn walk(dir: &Path, age: Duration, delete: bool, t: &mut Tally) {
    let Ok(rd) = fs::read_dir(dir) else {
        t.skipped += 1;
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(m) = fs::symlink_metadata(&p) else { continue };
        if m.file_attributes() & REPARSE != 0 {
            continue;
        }
        // The newer of created and modified: unpacked files keep old modified dates.
        let newest = [m.created(), m.modified()].into_iter().flatten().max().unwrap_or_else(SystemTime::now);
        let old = age.is_zero() || newest.elapsed().is_ok_and(|x| x > age);
        if m.is_dir() {
            walk(&p, age, delete, t);
            if delete && old {
                let _ = fs::remove_dir(&p); // succeeds only when empty
            }
        } else if old {
            if delete && fs::remove_file(&p).is_err() {
                t.skipped += 1;
            } else {
                t.bytes += m.len();
            }
        }
    }
}
fn total(id: &str, root: &Path, running: &[String], delete: bool) -> Tally {
    let mut t = Tally::default();
    folders(id, root, running).iter().for_each(|(p, age)| walk(p, *age, delete, &mut t));
    t
}

fn bin_size() -> u64 {
    use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    // SAFETY: a zeroed struct with cbSize set is what the call expects.
    unsafe {
        let mut i: SHQUERYRBINFO = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
        if SHQueryRecycleBinW(std::ptr::null(), &mut i) == 0 { i.i64Size.max(0) as u64 } else { 0 }
    }
}
fn empty_bin() -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::SHEmptyRecycleBinW;
    // SAFETY: null window and null root mean "no owner, all drives"; 7 = no confirmation, progress or sound.
    let r = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), 7) };
    if r == 0 { Ok(()) } else { Err(format!("The Recycle Bin could not be emptied ({r:#x})")) }
}

const MB: f64 = 1_000_000.0;
pub fn scan() -> Result<Vec<Item>, String> {
    let (root, run) = (local()?, crate::procs::names()?);
    let size = |id| total(id, &root, &run, false).bytes as f64 / MB;
    let open = browsers(&root, &run).1;
    let note = if open.is_empty() { "Passwords, history and sign-ins stay".into() } else { format!("Close {} to include it", open.join(" and ")) };
    Ok(vec![
        Item { id: "temp", name: "Temporary files", note: "Yours only, older than one day".into(), mb: size("temp"), on: true },
        Item { id: "browser", name: "Browser cache", note, mb: size("browser"), on: true },
        Item { id: "dump", name: "Crash reports", note: "Keep them if you are chasing a crash".into(), mb: size("dump"), on: false },
        Item { id: "bin", name: "Recycle Bin", note: "Cannot be recovered afterwards".into(), mb: bin_size() as f64 / MB, on: false },
    ])
}
pub fn clean(ids: &[String]) -> Result<Cleaned, String> {
    // With administrator rights, a planted link swapped in mid-delete could reach system files.
    if crate::win::is_admin() {
        return Err("Cleanup is off while the app runs as administrator. Start it normally.".into());
    }
    let (root, run) = (local()?, crate::procs::names()?);
    let mut all = Tally::default();
    let mut bin = Ok(());
    for id in ids {
        if id == "bin" {
            let size = bin_size();
            if size > 0 {
                bin = empty_bin();
                all.bytes += if bin.is_ok() { size } else { 0 };
            }
        } else {
            let t = total(id, &root, &run, true);
            all.bytes += t.bytes;
            all.skipped += t.skipped;
        }
    }
    let mb = all.bytes as f64 / MB;
    if all.bytes > 0 {
        crate::history::add(format!("Cleaned {mb:.0} MB"), vec![])?;
    }
    bin.map(|_| Cleaned { mb, skipped: all.skipped })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_old_files_go_and_outside_folders_are_refused() {
        let root = local().unwrap();
        let d = root.join("wo-test");
        fs::create_dir_all(d.join("sub")).unwrap();
        fs::write(d.join(r"sub\new.txt"), "12345").unwrap();
        let mut t = Tally::default();
        walk(&d, DAY, true, &mut t);
        assert_eq!((t.bytes, d.join(r"sub\new.txt").exists()), (0, true));
        walk(&d, Duration::ZERO, true, &mut t);
        assert_eq!((t.bytes, d.join("sub").exists(), d.exists()), (5, false, true));
        fs::remove_dir(&d).unwrap();
        assert!(inside(&root, &root).is_none());
        assert!(inside(&root, Path::new(r"C:\")).is_none());
        assert!(inside(&root, &crate::win::windir()).is_none());
    }
    #[test]
    fn open_browsers_are_left_alone() {
        let root = local().unwrap().join("wo-browser");
        let c = root.join(r"Google\Chrome\User Data\Default\Cache\Cache_Data");
        fs::create_dir_all(&c).unwrap();
        let (dirs, open) = browsers(&root, &["CHROME.EXE".into()]);
        assert_eq!((dirs.len(), open), (0, vec!["Chrome"]));
        assert_eq!(browsers(&root, &[]).0.len(), 1);
        fs::remove_dir_all(&root).unwrap();
    }
}
