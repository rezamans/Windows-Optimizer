//! What the app changed, with the old values needed to undo it. Stored in %LOCALAPPDATA%.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Raw {
    pub kind: u32,
    pub bytes: Vec<u8>,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum Saved {
    Reg { path: String, name: String, old: Option<Raw>, new: Raw },
    Power { old: String, new: String },
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    pub id: u64,
    pub when: String,
    pub what: String,
    #[serde(default)]
    pub saved: Vec<Saved>,
    #[serde(default)]
    pub undone: bool,
}
#[derive(Serialize)]
pub struct View {
    id: u64,
    when: String,
    what: String,
    undo: bool,
}

static LOCK: Mutex<()> = Mutex::new(());

fn file() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    let base = PathBuf::from(base);
    settle(&base.join("com.windowsoptimizer.desktop").join("history.json"), &base.join("Windows Optimizer History"))
}
pub fn folder() -> Result<PathBuf, String> {
    file()?.parent().map(Path::to_path_buf).ok_or("No folder for the history".into())
}
/// The old values live outside the app's own folder, because the uninstaller can clear that one and undo would be lost.
/// A history from an earlier version is copied over once.
fn settle(old: &Path, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let new = dir.join("history.json");
    if !new.exists() && old.exists() {
        let tmp = dir.join("history.copy");
        std::fs::copy(old, &tmp).and_then(|_| std::fs::rename(&tmp, &new)).map_err(|e| format!("The earlier history could not be copied: {e}"))?;
    }
    Ok(new)
}
/// A damaged file is an error, not an empty list: overwriting it would lose the saved old values.
pub fn load() -> Result<Vec<Entry>, String> {
    match std::fs::read(file()?) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("The history file is damaged: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.to_string()),
    }
}
fn change<T>(f: impl FnOnce(&mut Vec<Entry>) -> T) -> Result<T, String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = load()?;
    let r = f(&mut all);
    let (path, bytes) = (file()?, serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| format!("History could not be saved: {e}"))?;
    Ok(r)
}
pub fn add(what: String, saved: Vec<Saved>) -> Result<u64, String> {
    change(|all| {
        let id = (crate::win::unix().as_millis() as u64).max(all.first().map_or(0, |e| e.id + 1));
        all.insert(0, Entry { id, when: crate::win::local_time(), what, saved, undone: false });
        id
    })
}
pub fn remove(id: u64) -> Result<(), String> {
    change(|all| all.retain(|e| e.id != id))
}
pub fn mark_undone(id: u64) -> Result<(), String> {
    change(|all| all.iter_mut().filter(|e| e.id == id).for_each(|e| e.undone = true))
}
pub fn views() -> Result<Vec<View>, String> {
    Ok(load()?
        .into_iter()
        .map(|e| View { undo: !e.saved.is_empty() && !e.undone, what: if e.undone { e.what + " (undone)" } else { e.what }, id: e.id, when: e.when })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::settle;
    #[test]
    fn an_earlier_history_is_copied_once_and_never_overwrites() {
        let t = std::env::temp_dir().join(format!("wo-history-{}", std::process::id()));
        let (old, dir) = (t.join("old.json"), t.join("new"));
        std::fs::create_dir_all(&t).unwrap();
        assert!(!settle(&old, &dir).unwrap().exists());
        std::fs::write(&old, "first").unwrap();
        let new = settle(&old, &dir).unwrap();
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "first");
        std::fs::write(&old, "second").unwrap();
        settle(&old, &dir).unwrap();
        std::fs::remove_file(&old).unwrap();
        assert_eq!(std::fs::read_to_string(settle(&old, &dir).unwrap()).unwrap(), "first");
        std::fs::remove_dir_all(&t).unwrap();
    }
}
