//! Reversible per-user settings. No services, policies, Defender, firewall or update settings are touched.
use crate::history::{self, Raw, Saved};
use serde::Serialize;
use winreg::enums::*;
use winreg::{RegKey, RegValue};

enum V {
    D(u32),
    S(&'static str),
}
type R = (&'static str, &'static str, V);
struct Tweak {
    id: &'static str,
    level: u8,
    name: &'static str,
    effect: &'static str,
    cost: &'static str,
    regs: &'static [R],
}
const CDM: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const ADV: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const HIGH_PERF: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
const SCHEMES: &str = r"SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes";

static ALL: &[Tweak] = &[
    Tweak { id: "ads", level: 0, name: "Hide suggestions and ads in Windows", effect: "Fewer interruptions. No speed gain expected.", cost: "None",
        regs: &[(CDM, "SubscribedContent-338388Enabled", V::D(0)), (CDM, "SubscribedContent-338389Enabled", V::D(0)), (CDM, "SubscribedContent-338393Enabled", V::D(0)),
            (CDM, "SubscribedContent-353694Enabled", V::D(0)), (CDM, "SubscribedContent-353696Enabled", V::D(0)), (CDM, "SilentInstalledAppsEnabled", V::D(0)),
            (ADV, "Start_IrisRecommendations", V::D(0)), (ADV, "ShowSyncProviderNotifications", V::D(0))] },
    Tweak { id: "adid", level: 0, name: "Turn off the advertising ID", effect: "Apps cannot use it to profile you. No speed gain expected.", cost: "Ads become less personal",
        regs: &[(r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", V::D(0))] },
    Tweak { id: "sense", level: 0, name: "Turn on Storage Sense", effect: "Windows clears temporary files by itself.", cost: "Old temporary files are removed",
        regs: &[(r"Software\Microsoft\Windows\CurrentVersion\StorageSense\Parameters\StoragePolicy", "01", V::D(1))] },
    Tweak { id: "rec", level: 1, name: "Turn off background screen recording", effect: "Less graphics and disk work while apps run.", cost: "No instant replay clips",
        regs: &[(r"System\GameConfigStore", "GameDVR_Enabled", V::D(0)), (r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", V::D(0))] },
    Tweak { id: "fx", level: 1, name: "Reduce animations and transparency", effect: "Helps mostly on weak graphics. Complete after you sign in again.", cost: "Plainer look",
        regs: &[(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency", V::D(0)), (r"Control Panel\Desktop\WindowMetrics", "MinAnimate", V::S("0")), (ADV, "TaskbarAnimations", V::D(0))] },
    Tweak { id: "menu", level: 1, name: "Open menus sooner", effect: "Shorter menu delay after you sign in again. Feels faster, measures the same.", cost: "Menus open more easily by accident",
        regs: &[(r"Control Panel\Desktop", "MenuShowDelay", V::S("100"))] },
    Tweak { id: "power", level: 2, name: "High performance power plan", effect: "The processor reaches full speed sooner.", cost: "More heat, shorter battery life", regs: &[] },
];

#[derive(Serialize)]
pub struct View {
    pub id: &'static str,
    level: u8,
    name: &'static str,
    effect: &'static str,
    cost: &'static str,
    pub done: bool,
    /// Why it cannot be used on this PC, if so.
    na: Option<&'static str>,
}

fn raw(v: &V) -> Raw {
    match v {
        V::D(d) => Raw { kind: 4, bytes: d.to_le_bytes().to_vec() },
        V::S(s) => Raw { kind: 1, bytes: s.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect() },
    }
}
fn kind(k: u32) -> Result<RegType, String> {
    Ok(match k {
        1 => REG_SZ,
        2 => REG_EXPAND_SZ,
        3 => REG_BINARY,
        4 => REG_DWORD,
        7 => REG_MULTI_SZ,
        11 => REG_QWORD,
        _ => return Err(format!("unsupported registry type {k}")),
    })
}
fn get(path: &str, name: &str) -> Result<Option<Raw>, String> {
    let gone = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    let key = match RegKey::predef(HKEY_CURRENT_USER).open_subkey(path) {
        Ok(k) => k,
        Err(e) if gone(&e) => return Ok(None),
        Err(e) => return Err(format!("{path}: {e}")),
    };
    match key.get_raw_value(name) {
        Ok(v) => {
            let r = Raw { kind: v.vtype.clone() as u32, bytes: v.bytes.to_vec() };
            kind(r.kind)?; // refuse now rather than fail at undo
            Ok(Some(r))
        }
        Err(e) if gone(&e) => Ok(None),
        Err(e) => Err(format!("{name}: {e}")),
    }
}
fn put(path: &str, name: &str, v: Option<&Raw>) -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(path).map_err(|e| format!("{path}: {e}"))?;
    match v {
        Some(r) => key.set_raw_value(name, &RegValue { vtype: kind(r.kind)?, bytes: r.bytes.clone().into() }),
        None => match key.delete_value(name) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        },
    }
    .map_err(|e| format!("{name}: {e}"))
}

fn plan() -> Option<String> {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(SCHEMES).ok()?.get_value("ActivePowerScheme").ok()
}
fn has(plan: &str) -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"{SCHEMES}\{plan}")).is_ok()
}
/// What Windows 11 uses when nobody has changed the setting.
fn standard(name: &str) -> V {
    match name {
        "01" => V::D(0),
        "MinAnimate" => V::S("1"),
        "MenuShowDelay" => V::S("400"),
        _ => V::D(1),
    }
}
fn set_plan(guid: &str) -> Result<(), String> {
    if guid.len() != 36 || !guid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("The saved power plan is not valid".into());
    }
    crate::win::system32("powercfg.exe", &["/setactive", guid])?;
    match plan() {
        Some(p) if p.eq_ignore_ascii_case(guid) => Ok(()),
        _ => Err("Windows did not switch the power plan".into()),
    }
}

pub fn list() -> Vec<View> {
    ALL.iter()
        .map(|t| {
            let power = t.id == "power";
            let done = if power { plan().is_some_and(|p| p.eq_ignore_ascii_case(HIGH_PERF)) } else { t.regs.iter().all(|(p, n, v)| get(p, n) == Ok(Some(raw(v)))) };
            let na = (power && !done && (!has(HIGH_PERF) || plan().is_none())).then_some("This PC does not offer this plan");
            View { id: t.id, level: t.level, name: t.name, effect: t.effect, cost: t.cost, done, na }
        })
        .collect()
}

/// Old values are on disk before the first write. If any write fails, everything is put back.
/// With `on` false the settings go to what Windows ships with; that can be undone from History as well.
pub fn apply(ids: &[String], on: bool) -> Result<(), String> {
    let picked: Vec<&Tweak> = ids.iter().map(|i| ALL.iter().find(|t| t.id == i).ok_or(format!("Unknown setting: {i}"))).collect::<Result<_, _>>()?;
    let mut saved = vec![];
    for t in &picked {
        for (path, name, v) in t.regs {
            let (old, new) = (get(path, name)?, if on { raw(v) } else { raw(&standard(name)) });
            if old.as_ref() != Some(&new) {
                saved.push(Saved::Reg { path: path.to_string(), name: name.to_string(), old, new });
            }
        }
        if t.id == "power" {
            let to = if on { HIGH_PERF } else { BALANCED };
            let old = plan().filter(|_| has(to)).ok_or("This PC does not offer that power plan")?;
            if !old.eq_ignore_ascii_case(to) {
                saved.push(Saved::Power { old, new: to.into() });
            }
        }
    }
    if saved.is_empty() {
        return Ok(());
    }
    let names = picked.iter().map(|t| t.name).collect::<Vec<_>>().join(", ");
    let id = history::add(if on { names } else { format!("Set back to the Windows default: {names}") }, saved.clone())?;
    for (i, s) in saved.iter().enumerate() {
        let r = match s {
            Saved::Reg { path, name, new, .. } => put(path, name, Some(new)),
            Saved::Power { new, .. } => set_plan(new),
        };
        if let Err(e) = r {
            let back: Vec<_> = saved[..=i].iter().filter_map(|s| restore(s).err()).collect();
            if back.is_empty() {
                history::remove(id)?;
                return Err(format!("{e}. Nothing was changed."));
            }
            return Err(format!("{e}. Some settings could not be put back; use Undo in History."));
        }
    }
    Ok(())
}

/// The history file can be edited by other programs, so undo touches only settings this app knows.
fn known(s: &Saved) -> bool {
    match s {
        Saved::Reg { path, name, new, .. } => ALL.iter().flat_map(|t| t.regs).any(|(p, n, v)| p == path && n == name && (raw(v) == *new || raw(&standard(n)) == *new)),
        Saved::Power { new, .. } => new == HIGH_PERF || new == BALANCED,
    }
}

/// Ok(false) means the value was changed by someone else since, so it is left alone.
fn restore(s: &Saved) -> Result<bool, String> {
    match s {
        Saved::Reg { path, name, old, new } => {
            let cur = get(path, name)?;
            if cur == *old {
                return Ok(true);
            }
            if cur.as_ref() != Some(new) {
                return Ok(false);
            }
            put(path, name, old.as_ref()).map(|_| true)
        }
        Saved::Power { old, new } => {
            let cur = plan().unwrap_or_default();
            if cur.eq_ignore_ascii_case(old) {
                return Ok(true);
            }
            if !cur.eq_ignore_ascii_case(new) {
                return Ok(false);
            }
            set_plan(old).map(|_| true)
        }
    }
}

pub fn undo(id: u64) -> Result<String, String> {
    let e = history::load()?.into_iter().find(|e| e.id == id && !e.undone && !e.saved.is_empty()).ok_or("This change cannot be undone")?;
    if !e.saved.iter().all(known) {
        return Err("This history entry was altered, so it was not used".into());
    }
    let mut left = 0;
    let mut failed = vec![];
    for s in e.saved.iter().rev() {
        match restore(s) {
            Ok(true) => {}
            Ok(false) => left += 1,
            Err(x) => failed.push(x),
        }
    }
    if !failed.is_empty() {
        return Err(failed.join("; "));
    }
    history::mark_undone(id)?;
    Ok(if left == 0 { "Change undone".into() } else { format!("Undone. {left} setting(s) had been changed since, so they were left as they are") })
}

#[cfg(test)]
mod tests {
    use super::*;
    const P: &str = r"Software\WindowsOptimizerTest";
    fn reg(name: &str, old: Option<Raw>, new: u32) -> Saved {
        Saved::Reg { path: P.into(), name: name.into(), old, new: raw(&V::D(new)) }
    }
    #[test]
    fn restore_puts_back_missing_and_existing_values() {
        let old = Raw { kind: 1, bytes: vec![65, 0, 0, 0] };
        put(P, "a", Some(&raw(&V::D(0)))).unwrap();
        put(P, "b", Some(&raw(&V::D(0)))).unwrap();
        put(P, "c", Some(&raw(&V::D(7)))).unwrap();
        assert_eq!(restore(&reg("a", None, 0)), Ok(true));
        assert_eq!(get(P, "a"), Ok(None));
        assert_eq!(restore(&reg("b", Some(old.clone()), 0)), Ok(true));
        assert_eq!(get(P, "b"), Ok(Some(old)));
        assert_eq!(restore(&reg("c", None, 0)), Ok(false));
        assert_eq!(get(P, "c"), Ok(Some(raw(&V::D(7)))));
        RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(P).unwrap();
    }
    #[test]
    fn apply_then_undo_returns_every_value() {
        let ids: Vec<String> = ALL.iter().filter(|t| t.id != "power").map(|t| t.id.to_string()).collect();
        let snap = || ALL.iter().flat_map(|t| t.regs).map(|(p, n, _)| get(p, n).unwrap()).collect::<Vec<_>>();
        let before = snap();
        if list().iter().any(|t| t.done) {
            return; // a real PC where some are already on
        }
        apply(&ids, true).unwrap();
        assert!(list().iter().filter(|t| t.id != "power").all(|t| t.done));
        let id = history::load().unwrap().iter().find(|h| !h.saved.is_empty() && !h.undone).unwrap().id;
        undo(id).unwrap();
        assert_eq!(snap(), before);
        assert!(undo(id).is_err());
        apply(&ids, true).unwrap();
        apply(&ids, false).unwrap();
        assert!(list().iter().filter(|t| t.id != "power").all(|t| !t.done));
        for _ in 0..2 {
            let id = history::load().unwrap().iter().find(|h| !h.saved.is_empty() && !h.undone).unwrap().id;
            undo(id).unwrap();
            history::remove(id).unwrap();
        }
        assert_eq!(snap(), before);
        history::remove(id).unwrap();
    }
    #[test]
    fn altered_history_is_refused() {
        assert!(!known(&reg("a", None, 0)));
        let (p, n, v) = &ALL[0].regs[0];
        let mut s = Saved::Reg { path: p.to_string(), name: n.to_string(), old: None, new: raw(v) };
        assert!(known(&s));
        if let Saved::Reg { path, .. } = &mut s {
            *path = r"Software\Microsoft\Windows\CurrentVersion\Run".into();
        }
        assert!(!known(&s));
    }
    #[test]
    fn unknown_ids_and_bad_plans_are_refused() {
        assert!(apply(&["nope".into()], true).is_err());
        assert!(set_plan("/delete x").is_err());
    }
}
