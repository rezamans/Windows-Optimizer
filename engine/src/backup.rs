//! Copies a profile to a folder the person chose, with Windows' own robocopy. Nothing in the profile is changed.
use crate::win::{console, on_this_pc, wide};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Debug, PartialEq)]
pub struct Done {
    path: String,
    log: String,
    files: u64,
    bytes: u64,
    /// Files that could not be read, mostly because they were open.
    failed: u64,
}
/// Quotes and line breaks could change the command, and Windows does not allow them in names anyway.
fn safe(p: &str) -> bool {
    on_this_pc(p) && !p.contains(['"', '<', '>', '|', '?', '*']) && !p.chars().any(|c| c.is_control()) && !p.split('\\').any(|s| s == "..")
}
fn inside(child: &Path, parent: &Path) -> bool {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    low(child).starts_with(low(parent))
}
fn arguments(from: &str, to: &str, log: &str, admin: bool, loaded: bool) -> String {
    let mut a = format!("\"{from}\" \"{to}\" /E /XJ /R:1 /W:1 /COPY:DAT /DCOPY:DAT /XA:O /NDL /NP /BYTES /TEE /UNILOG:\"{log}\" /XD \"{from}\\AppData\\Local\\Temp\" \"{from}\\AppData\\Local\\Microsoft\\Windows\\INetCache\"");
    if loaded {
        // The registry files of someone who is signed in are always open.
        a += " /XF NTUSER.DAT* ntuser.dat.LOG* UsrClass.dat*";
    }
    if admin {
        a += " /B";
    }
    a
}
/// Total, copied, skipped, mismatch, failed, extras. The words are translated by Windows, the order is not.
fn totals(log: &str) -> Option<(u64, u64, u64)> {
    let rows: Vec<Vec<u64>> = log
        .lines()
        .rev()
        .take(20)
        .filter_map(|l| {
            let n: Vec<u64> = l.split_once(':')?.1.split_whitespace().map(|x| x.parse().ok()).collect::<Option<_>>()?;
            (n.len() == 6).then_some(n)
        })
        .collect();
    // Read from the end: bytes, files, folders.
    let [bytes, files, _folders] = rows.as_slice() else { return None };
    Some((files[1], bytes[1], files[4]))
}
fn read_log(p: &Path) -> String {
    let b = std::fs::read(p).unwrap_or_default();
    String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())
}
fn copy(from: &str, folder: &str, admin: bool, loaded: bool) -> Result<Done, String> {
    let (src, folder) = (Path::new(from), Path::new(folder));
    let name = src.file_name().ok_or("Unknown profile")?.to_string_lossy();
    let base = format!("{name} {}", crate::win::local_time().replace(':', "."));
    let (to, log) = (folder.join(&base), folder.join(format!("{base} log.txt")));
    let (to_s, log_s) = (to.to_string_lossy().into_owned(), log.to_string_lossy().into_owned());
    if !safe(from) || !safe(&to_s) || !safe(&log_s) {
        return Err("Choose a folder on a drive with a letter".into());
    }
    if inside(&to, src) {
        return Err("Choose a folder outside this profile".into());
    }
    if !folder.is_dir() {
        return Err("The chosen folder is not there".into());
    }
    if to.exists() || log.exists() {
        return Err("A backup was made less than a minute ago. Try again in a minute".into());
    }
    let code = console("robocopy.exe", &arguments(from, &to_s, &log_s, admin, loaded), admin, 12 * 3600)?;
    // Below 8 everything was copied; 8 means some files were not; anything else did not finish.
    let (files, bytes, failed) = totals(&read_log(&log)).filter(|_| code < 16).ok_or(format!("The backup did not finish, so do not rely on it. What was copied is in {to_s}"))?;
    if code & 8 != 0 && failed == 0 {
        return Err(format!("Some folders could not be copied. See {log_s}"));
    }
    Ok(Done { path: to_s, log: log_s, files, bytes, failed })
}
/// The person's own profile is copied without administrator rights. Any other needs permission.
pub fn run(sid: &str, folder: &str) -> Result<Done, String> {
    let p = crate::users::profile(sid)?;
    let path = p["path"].as_str().unwrap_or_default();
    let d = copy(path, folder, p["me"] != true, p["loaded"] == true)?;
    let _ = crate::history::add(format!("Backed up {path} to {}{}", d.path, if d.failed > 0 { format!(", {} files not copied", d.failed) } else { String::new() }), vec![]);
    Ok(d)
}
/// The Windows window for choosing a folder. None when it is closed without a choice.
pub fn pick() -> Option<String> {
    use windows_sys::Win32::System::{Com::CoTaskMemFree, Ole::{OleInitialize, OleUninitialize}};
    use windows_sys::Win32::UI::Shell::{SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW};
    // This window needs a thread of its own that was set up for it.
    let owner = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as usize;
    std::thread::spawn(move || {
        let title = wide("Choose where the backup is saved");
        let mut b = [0u16; 260];
        // SAFETY: the struct is zeroed as the call expects, the texts outlive it, and the returned list is freed once.
        unsafe {
            if OleInitialize(std::ptr::null()) < 0 {
                return None;
            }
            let mut i: BROWSEINFOW = std::mem::zeroed();
            i.hwndOwner = owner as _;
            i.lpszTitle = title.as_ptr();
            i.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
            let l = SHBrowseForFolderW(&i);
            let ok = !l.is_null() && SHGetPathFromIDListW(l, b.as_mut_ptr()) != 0;
            CoTaskMemFree(l as _);
            OleUninitialize();
            ok.then(|| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]))
        }
    })
    .join()
    .ok()?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_path_cannot_carry_a_command() {
        assert!(safe(r"D:\Backups\سارا 2026") && safe(r"C:\a&b $x"));
        for p in ["D:\\", r"\\server\x", r"D:\..\x", "D:\\a\" /PURGE", "D:\\a\nb", "D:x", ""] {
            assert!(!safe(p), "{p}");
        }
        assert!(inside(Path::new(r"C:\Users\SAM\Desktop\x"), Path::new(r"C:\Users\sam")) && !inside(Path::new(r"C:\Users\sam2\x"), Path::new(r"C:\Users\sam")));
        for (admin, loaded) in [(true, true), (false, false)] {
            let a = arguments("C:\\a", "D:\\b", "D:\\l", admin, loaded);
            assert!(["/MIR", "/PURGE", "/MOV"].iter().all(|x| !a.contains(x)) && a.ends_with(" /B") == admin && a.contains("NTUSER") == loaded, "{a}");
        }
    }
    #[test]
    fn the_summary_is_read_in_any_language() {
        let l = "\r\n               Insgesamt   Kopiert\r\nVerzeich.:         3         2         1         0         0         0\r\n  Dateien:        12        10         1         0         1         0\r\n    Bytes:      5000      4000       500         0       500         0\r\n   Zeiten:   0:00:01   0:00:00                       0:00:00   0:00:00\r\n   Beendet: Samstag\r\n";
        assert_eq!(totals(l), Some((10, 4000, 1)));
        assert_eq!(totals("  Files : *.*\r\n"), None);
    }
    #[test]
    #[ignore = "needs the real robocopy; CI runs it"]
    fn copies_everything_and_says_what_was_open() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = std::env::temp_dir().join("wo-backup-test");
        let _ = std::fs::remove_dir_all(&t);
        let (src, dst) = (t.join("user x"), t.join("to here"));
        for d in ["Desktop/سارا", "AppData/Local/Temp"] {
            std::fs::create_dir_all(src.join(d)).unwrap();
        }
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("Desktop/سارا/نامه.txt"), "hello").unwrap();
        std::fs::write(src.join("AppData/Local/Temp/junk"), "x").unwrap();
        std::fs::write(src.join("open.txt"), "x").unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(src.join("open.txt")).unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let d = copy(&s(&src), &s(&dst), false, false).unwrap();
        drop(lock);
        assert_eq!((d.files, d.failed, d.bytes), (1, 1, 5), "{d:?}");
        assert_eq!(std::fs::read_to_string(Path::new(&d.path).join("Desktop/سارا/نامه.txt")).unwrap(), "hello");
        assert!(!Path::new(&d.path).join("AppData/Local/Temp").exists() && src.join("open.txt").exists());
        assert!(copy(&s(&src), &s(&src.join("Desktop")), false, false).is_err());
        std::fs::remove_dir_all(&t).unwrap();
    }
}
