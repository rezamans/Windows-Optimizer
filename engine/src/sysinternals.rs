//! Opens Microsoft's Sysinternals tools when they are on this PC. This app holds no copy and downloads nothing:
//! Microsoft does not allow others to pass them on, and its own packages keep themselves up to date.
use std::path::{Path, PathBuf};

/// The only programs this page can open: tools with a window. Command-line tools such as PsExec are left out.
const TOOLS: [(&str, &str); 6] = [("procexp", "procexp.exe"), ("autoruns", "Autoruns.exe"), ("procmon", "Procmon.exe"), ("tcpview", "tcpview.exe"), ("rammap", "RAMMap.exe"), ("adexplorer", "ADExplorer.exe")];

/// Where Microsoft Store and winget put the suite, for this person and for everyone.
fn places() -> Vec<PathBuf> {
    let at = |v: &str, p: &str| std::env::var_os(v).map(|b| Path::new(&b).join(p));
    [
        at("LOCALAPPDATA", r"Microsoft\WindowsApps\Microsoft.SysinternalsSuite_8wekyb3d8bbwe"),
        at("ProgramFiles", r"WinGet\Packages\Microsoft.Sysinternals.Suite_Microsoft.Winget.Source_8wekyb3d8bbwe"),
        at("LOCALAPPDATA", r"Microsoft\WinGet\Packages\Microsoft.Sysinternals.Suite_Microsoft.Winget.Source_8wekyb3d8bbwe"),
    ]
    .into_iter()
    .flatten()
    .collect()
}
fn find(id: &str, places: &[PathBuf]) -> Option<PathBuf> {
    let file = TOOLS.iter().find(|t| t.0 == id)?.1;
    // The Store leaves a link that cannot be followed as a file, so only the name itself is checked.
    places.iter().map(|p| p.join(file)).find(|p| p.symlink_metadata().is_ok_and(|m| !m.is_dir()))
}
/// The names of the tools that are here.
pub fn here() -> Vec<&'static str> {
    let p = places();
    TOOLS.iter().map(|t| t.0).filter(|id| find(id, &p).is_some()).collect()
}
pub fn open(id: &str) -> Result<(), String> {
    crate::win::open_program(&find(id, &places()).ok_or("This tool is not on this PC")?, "")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_listed_tools_are_found() {
        let d = std::env::temp_dir().join(format!("wo-sys-{}", std::process::id()));
        std::fs::create_dir_all(d.join("RAMMap.exe")).unwrap();
        for f in ["procexp.exe", "PsExec.exe"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        let p = [d.join("missing"), d.clone()];
        assert_eq!(find("procexp", &p), Some(d.join("procexp.exe")));
        for id in ["rammap", "tcpview", "PsExec", "psexec", "", r"..\procexp"] {
            assert_eq!(find(id, &p), None, "{id}");
        }
        std::fs::remove_dir_all(&d).unwrap();
        assert!(open("cmd").is_err());
    }
}
