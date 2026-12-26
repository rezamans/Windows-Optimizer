//! What the app changed, with the old values needed to undo it. Stored in %LOCALAPPDATA%.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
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
    let dir = PathBuf::from(base).join("net.rezamansouri.windowsoptimizer");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("history.json"))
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
        let now = chrono::Local::now();
        let id = (now.timestamp_millis() as u64).max(all.first().map_or(0, |e| e.id + 1));
        all.insert(0, Entry { id, when: now.format("%Y-%m-%d %H:%M").to_string(), what, saved, undone: false });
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
