//! Installed drivers, hardware without a working driver, and what Windows Update offers for it.
//! Downloads come from Windows Update only, through Windows' own update service.
use serde_json::Value;

const LIST: &str = r"$d=@(Get-CimInstance Win32_PnPSignedDriver | Where-Object { $_.DeviceName -and $_.DriverVersion } | ForEach-Object { [pscustomobject]@{ cls=[string]$_.DeviceClass; dev=[string]$_.DeviceName; ver=[string]$_.DriverVersion; date=$(if($_.DriverDate){$_.DriverDate.ToString('yyyy-MM-dd')}else{''}); src=[string]$_.DriverProviderName; hw=[string]$_.HardWareID } }); ConvertTo-Json -InputObject $d -Compress";
const OFFERED: &str = r#"$s=(New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher(); $r=$s.Search("IsInstalled=0 and Type='Driver' and IsHidden=0"); $d=@($r.Updates | ForEach-Object { [pscustomobject]@{ id=[string]$_.Identity.UpdateID; cls=[string]$_.DriverClass; mb=[math]::Round($_.MaxDownloadSize/1MB,1); title=[string]$_.Title; hw=[string]$_.DriverHardwareID; dev=[string]$_.DriverModel; date=$(if($_.DriverVerDate){$_.DriverVerDate.ToString('yyyy-MM-dd')}else{''}) } }); ConvertTo-Json -InputObject $d -Compress"#;
const PROBLEMS: &str = r"$d=@(Get-CimInstance Win32_PnPEntity -Filter 'ConfigManagerErrorCode<>0'|ForEach-Object{[pscustomobject]@{dev=[string]$_.Name;cls=[string]$_.PNPClass;code=[int]$_.ConfigManagerErrorCode;hw=[string]@($_.HardwareID)[0]}});ConvertTo-Json -InputObject $d -Compress";

/// Hardware that Windows found but that does not work. Code 28 means no driver is installed.
pub fn problems() -> Result<Value, String> {
    crate::win::powershell(PROBLEMS)
}
fn is_id(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() })
}
fn install_command(ids: &[String]) -> String {
    let want = ids.iter().map(|i| format!("'{i}'")).collect::<Vec<_>>().join(",");
    format!("$s=New-Object -ComObject Microsoft.Update.Session;$r=$s.CreateUpdateSearcher().Search('IsInstalled=0 and Type=''Driver'' and IsHidden=0');$u=New-Object -ComObject Microsoft.Update.UpdateColl;$w=@({want});foreach($x in $r.Updates){{if($w -contains $x.Identity.UpdateID){{if(-not $x.EulaAccepted){{$x.AcceptEula()}};[void]$u.Add($x)}}}};if($u.Count -ne $w.Count){{exit 70}};Write-Host 'Downloading from Windows Update';$d=$s.CreateUpdateDownloader();$d.Updates=$u;if($d.Download().ResultCode -ne 2){{exit 71}};Write-Host 'Installing';$i=$s.CreateUpdateInstaller();$i.Updates=$u;$q=$i.Install();if($q.ResultCode -ne 2){{exit 72}};if($q.RebootRequired){{exit 3010}}")
}
/// Downloads and installs the chosen drivers. True when the PC has to restart to finish.
pub fn install(ids: &[String]) -> Result<bool, String> {
    if ids.is_empty() || ids.len() > 30 || !ids.iter().all(|i| is_id(i)) {
        return Err("Unknown driver".into());
    }
    let restart = match crate::win::elevated_for(&install_command(ids), 3600)? {
        0 => false,
        3010 => true,
        70 => return Err("Windows Update no longer offers this driver. Scan again".into()),
        71 => return Err("The download did not finish. Check the connection and try again".into()),
        72 => return Err("Windows could not install every driver. Scan again to see what is left".into()),
        _ => return Err("Windows Update refused the installation".into()),
    };
    let _ = crate::history::add(format!("Installed {} driver{} from Windows Update", ids.len(), if ids.len() > 1 { "s" } else { "" }), vec![]);
    Ok(restart)
}
/// "PCI\\VEN_8086&DEV_A0F0&SUBSYS_…" becomes "VEN_8086&DEV_A0F0", which is what the catalog finds.
fn catalog(hw: &str) -> Option<String> {
    let id = hw.split_once('\\')?.1;
    let id = id.split('&').take(2).collect::<Vec<_>>().join("&");
    (!id.is_empty() && id.len() < 100 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_&-.".contains(&b))).then(|| format!("https://www.catalog.update.microsoft.com/Search.aspx?q={}", id.replace('&', "%26")))
}
/// Opens Microsoft's own driver catalog in the browser, for hardware Windows Update has nothing for.
pub fn search_catalog(hw: &str) -> Result<(), String> {
    let url = catalog(hw).ok_or("This device did not report an ID to search for")?;
    std::process::Command::new(crate::win::windir().join("explorer.exe")).arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub fn installed() -> Result<Value, String> {
    match crate::win::powershell(LIST)? {
        Value::Array(a) if a.is_empty() => Err("Windows returned no drivers".into()),
        v => Ok(v),
    }
}
pub fn offered() -> Result<Value, String> {
    crate::win::powershell(OFFERED).map_err(|e| format!("Windows Update could not be checked: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_update_ids_and_hardware_ids_pass() {
        assert!(is_id("f1b1a591-bb75-4b1c-9fbd-03eedb00cc9d"));
        for i in ["", "f1b1a591-bb75-4b1c-9fbd-03eedb00cc9'", "f1b1a591xbb75-4b1c-9fbd-03eedb00cc9d"] {
            assert!(!is_id(i) && install(&[i.to_string()]).is_err(), "{i}");
        }
        assert_eq!(catalog(r"PCI\VEN_8086&DEV_A0F0&SUBSYS_00748086&REV_20").unwrap(), "https://www.catalog.update.microsoft.com/Search.aspx?q=VEN_8086%26DEV_A0F0");
        for h in ["", "x", r"USB\", r"PCI\VEN_1 /x", r"PCI\a/../b"] {
            assert!(catalog(h).is_none(), "{h}");
        }
        assert!(!install_command(&["f1b1a591-bb75-4b1c-9fbd-03eedb00cc9d".into()]).contains(['"', '\n']));
    }
    /// Reads only. The scan needs Windows Update, which CI machines may have switched off.
    #[test]
    #[ignore]
    fn scans_for_missing_drivers() {
        println!("problems: {}", problems().unwrap());
        println!("offered: {:?}", offered().map(|v| v.to_string().chars().take(600).collect::<String>()));
        // An ID nobody offers goes all the way through the installer script without changing anything.
        if crate::win::is_admin() {
            println!("unknown id: {:?}", install(&["00000000-0000-0000-0000-000000000000".into()]));
        }
    }
    /// Needs real Windows (CI runs it); Wine has no PowerShell.
    #[test]
    #[ignore]
    fn lists_installed_drivers() {
        let v = super::installed().unwrap();
        assert!(v.as_array().unwrap().iter().all(|d| d["dev"].is_string() && d["ver"].is_string()));
    }
}
