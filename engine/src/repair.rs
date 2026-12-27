//! Checks and repairs Windows' own files with Windows' own tools, and makes restore points.
use crate::win::{elevated_for, elevated_shown};
use serde::Serialize;

/// The time in every line of the log lets this read only what the run itself wrote.
const READ_LOG: &str = "$l=@(Select-String -LiteralPath ((Split-Path ([Environment]::SystemDirectory))+'\\Logs\\CBS\\CBS.log') -SimpleMatch '[SR]'|ForEach-Object{$_.Line}|Where-Object{[string]::CompareOrdinal($_,$t) -ge 0});$b=@($l|Where-Object{$_ -match 'Cannot repair member file|Could not reproject'}).Count;$g=@($l|Where-Object{$_ -match 'Repairing corrupted file|Repaired file|Repairing [1-9]'}).Count;$s=$(if(-not $l.Count){3}elseif($b -and $g){4}elseif($b){2}elseif($g){1}else{0});";

/// Opens the ISO, finds the copy of this edition inside, and leaves its place in `$src`. Windows checks every file
/// it takes from there, so a changed ISO cannot bring in a changed file.
fn open_iso(iso: &str) -> String {
    format!("$iso='{iso}';$had=(Get-DiskImage -ImagePath $iso).Attached;$end={{param($c)if(-not $had){{[void](Dismount-DiskImage -ImagePath $iso)}};exit $c}};if(-not $had){{[void](Mount-DiskImage -ImagePath $iso -Access ReadOnly -ErrorAction Stop)}};$w=$null;try{{foreach($n in 1..20){{$q=(Get-DiskImage -ImagePath $iso|Get-Volume).DriveLetter;if($q){{break}};Start-Sleep -Milliseconds 500}};foreach($f in 'install.wim','install.esd'){{if($q -and (Test-Path ($q+':\\sources\\'+$f))){{$w=$q+':\\sources\\'+$f;break}}}};if(-not $w){{&$end 90}};$me=Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion';$fam={{param($b)switch([int]$b){{22631{{22621}}26200{{26100}}26300{{26100}}default{{$_}}}}}};$all=@(Get-WindowsImage -ImagePath $w|ForEach-Object{{Get-WindowsImage -ImagePath $w -Index $_.ImageIndex}});$fit=@($all|Where-Object{{(&$fam (([string]$_.Version).Split('.')[2])) -eq (&$fam $me.CurrentBuild)}});if(-not $fit.Count){{&$end 91}};$one=@($fit|Where-Object{{$_.EditionId -eq $me.EditionID}})[0];if(-not $one){{$one=$fit[0]}};$src=$(if($w -like '*.esd'){{'esd:'}}else{{'wim:'}})+$w+':'+$one.ImageIndex;Write-Host ('Source: '+$one.ImageName+' '+$one.Version)}}catch{{Write-Host $_.Exception.Message;&$end 90}};")
}
/// A file the person chose. Its path becomes part of a command, so quotes of any kind are refused.
fn is_iso(p: &str) -> bool {
    crate::win::on_this_pc(p) && p.to_lowercase().ends_with(".iso") && !p.contains(['\'', '"', '‘', '’', '‚', '‛', '“', '”', '„']) && !p.chars().any(char::is_control)
}
fn check_command(fix: bool, sfc: &str, iso: Option<&str>) -> String {
    let (dism, open, end) = match iso {
        // Only the ISO is used, so nothing is downloaded.
        Some(i) => ("-RestoreHealth -Source $src -LimitAccess", open_iso(i), "&$end "),
        None => (if fix { "-RestoreHealth" } else { "-ScanHealth" }, String::new(), "exit "),
    };
    format!("$t=(Get-Date).ToString('yyyy-MM-dd HH:mm:ss');$i=3;{open}Write-Host 'Step 1 of 2: the store that Windows repairs itself from';try{{$i=[int](Repair-WindowsImage -Online -NoRestart {dism} -ErrorAction Stop).ImageHealthState}}catch{{Write-Host $_.Exception.Message}};Write-Host 'Step 2 of 2: Windows system files';& ([Environment]::SystemDirectory+'\\sfc.exe') {sfc};{READ_LOG}{end}(100+10*$i+$s)")
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Health {
    /// "good", "bad" or "unknown": the store that repairs come from.
    store: &'static str,
    /// "good", "repaired", "partly", "bad" or "unknown": the files of Windows itself.
    files: &'static str,
}
fn health(code: u32) -> Option<Health> {
    if !(100..140).contains(&code) {
        return None;
    }
    let store = ["good", "bad", "bad", "unknown"][((code - 100) / 10) as usize];
    let files = *["good", "repaired", "bad", "unknown", "partly"].get(((code - 100) % 10) as usize)?;
    Some(Health { store, files })
}
/// DISM first, because the file check takes healthy copies from the store that DISM repairs.
pub fn windows_files(fix: bool, iso: &str) -> Result<Health, String> {
    if !iso.is_empty() && (!fix || !is_iso(iso) || !std::path::Path::new(iso).is_file()) {
        return Err("Choose an ISO file on a drive with a letter, without quotes in its name".into());
    }
    let code = elevated_shown(&check_command(fix, if fix { "/scannow" } else { "/verifyonly" }, (!iso.is_empty()).then_some(iso)), 3 * 3600)?;
    match code {
        90 => return Err("Windows could not find an installation in this ISO. The file may be damaged".into()),
        91 => return Err("This ISO holds a different version of Windows. The Repair page says which one fits".into()),
        _ => {}
    }
    let h = health(code).ok_or("The check was stopped before the end, so there is no result")?;
    let found = match h.files {
        "good" => "no damage found",
        "repaired" => "damage was repaired",
        "partly" => "some damage was repaired",
        "bad" => "damage found",
        _ => "no clear result",
    };
    let _ = crate::history::add(format!("{} Windows files: {found}", if fix { "Repaired" } else { "Checked" }), vec![]);
    Ok(h)
}

/// Which Windows this is, and which ISO can repair it.
pub fn this_windows() -> Result<serde_json::Value, String> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let k = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").map_err(|e| e.to_string())?;
    let s = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
    let build = crate::win::build_number();
    let language = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SYSTEM\CurrentControlSet\Control\Nls\Language").and_then(|k| k.get_value::<String, _>("InstallLanguage")).ok().and_then(|c| u32::from_str_radix(&c, 16).ok()).map(language).unwrap_or_default();
    Ok(serde_json::json!({ "edition": s("EditionID"), "version": s("DisplayVersion"), "build": format!("{build}.{}", k.get_value::<u32, _>("UBR").unwrap_or(0)), "language": language, "fits": fits(build, &s("DisplayVersion")), "arm": cfg!(target_arch = "aarch64") }))
}
/// 23H2, 25H2 and 26H2 are the same Windows as the version before, with more switched on, so the files are shared.
fn fits(build: u32, version: &str) -> String {
    match build {
        22621 | 22631 => "22H2 or 23H2".into(),
        26100 | 26200 | 26300 => "24H2, 25H2 or 26H2".into(),
        _ => version.to_string(),
    }
}
fn language(id: u32) -> String {
    let mut b = [0u16; 128];
    // SAFETY: the buffer is passed with its true length. 0x1002 asks for the English name, such as "English (Canada)".
    let n = unsafe { windows_sys::Win32::Globalization::GetLocaleInfoW(id, 0x72, b.as_mut_ptr(), b.len() as i32) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}

/// Windows makes at most one restore point a day. This leaves that rule alone, so nothing is left behind if it is stopped.
fn point_command(enable: bool) -> String {
    let on = if enable { "Enable-ComputerRestore -Drive ((Split-Path ([Environment]::SystemDirectory) -Qualifier)+'\\') -ErrorAction Stop;" } else { "" };
    format!("Write-Host 'Making a restore point';$m={{@(Get-ComputerRestorePoint -ErrorAction SilentlyContinue)|Sort-Object SequenceNumber|Select-Object -Last 1}};{on}$a=[int](&$m).SequenceNumber;try{{Checkpoint-Computer -Description 'Windows Optimizer' -RestorePointType MODIFY_SETTINGS -ErrorAction Stop -WarningAction SilentlyContinue}}catch{{}};$n=$null;foreach($i in 1..10){{$n=&$m;if([int]$n.SequenceNumber -gt $a){{exit 0}};if($i -gt 3 -and $n -and ((Get-Date)-[Management.ManagementDateTimeConverter]::ToDateTime($n.CreationTime)).TotalHours -lt 24){{exit 61}};Start-Sleep 1}};exit 60")
}
/// "made", "recent" when Windows already has one from the last 24 hours, or "none", mostly because System Protection is off.
pub fn restore_point(enable: bool) -> Result<&'static str, String> {
    match elevated_for(&point_command(enable), 600)? {
        0 => crate::history::add("Made a restore point".into(), vec![]).map(|_| "made"),
        60 => Ok("none"),
        61 => Ok("recent"),
        _ => Err("Windows could not turn on System Protection. A policy of your organization may control it".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_stopped_check_is_never_good_news() {
        assert_eq!(health(100), Some(Health { store: "good", files: "good" }));
        assert_eq!(health(114), Some(Health { store: "bad", files: "partly" }));
        assert_eq!(health(133), Some(Health { store: "unknown", files: "unknown" }));
        for c in [0, 1, 99, 105, 140, 0xC000013A] {
            assert_eq!(health(c), None, "{c}");
        }
        for c in [check_command(true, "/scannow", None), check_command(true, "/scannow", Some(r"D:\Win 11.iso")), check_command(false, "/verifyonly", None), point_command(true), point_command(false)] {
            assert!(!c.contains(['"', '\n']) && c.len() < 6000);
        }
    }
    #[test]
    fn only_an_iso_on_this_pc_and_the_right_version() {
        assert!(is_iso(r"D:\Images\Win11 25H2.ISO"));
        assert!(!is_iso(""));
        for p in [r"D:\a.wim", r"\\server\a.iso", r"D:\a'b.iso", "D:\\a’b.iso", "a.iso"] {
            assert!(!is_iso(p) && windows_files(true, p).is_err(), "{p}");
        }
        assert!(windows_files(true, r"D:\none.iso").is_err() && windows_files(false, r"D:\none.iso").is_err());
        assert_eq!((fits(26200, "25H2").as_str(), fits(28000, "26H1").as_str()), ("24H2, 25H2 or 26H2", "26H1"));
        println!("this Windows: {}", this_windows().unwrap());
    }
    /// Makes two small ISO files: one without Windows, one with an image that is not this Windows. Both must be refused and closed again.
    #[test]
    #[ignore = "mounts an ISO; needs administrator rights"]
    fn an_iso_that_does_not_fit_is_refused_and_closed() {
        let dir = std::env::temp_dir().join("wo iso test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("files/sources")).unwrap();
        std::fs::write(dir.join("files/sources/readme.txt"), "x").unwrap();
        let make = r#"$ErrorActionPreference='Stop';$d=$args[0];
Add-Type -TypeDefinition 'using System;using System.IO;using System.Runtime.InteropServices.ComTypes;public static class W{public static void Save(object o,string p){var s=(IStream)o;var b=new byte[2048];using(var f=File.Create(p)){while(true){var n=System.Runtime.InteropServices.Marshal.AllocHGlobal(4);s.Read(b,b.Length,n);int c=System.Runtime.InteropServices.Marshal.ReadInt32(n);System.Runtime.InteropServices.Marshal.FreeHGlobal(n);if(c==0)break;f.Write(b,0,c);}}}}'
function Iso($to){$f=New-Object -ComObject IMAPI2FS.MsftFileSystemImage;$f.FileSystemsToCreate=4;$f.FreeMediaBlocks=0;$f.VolumeName='WOTEST';$f.Root.AddTree("$d\files",$false);[W]::Save($f.CreateResultImage().ImageStream,$to)}
Iso "$d\plain.iso"
New-WindowsImage -CapturePath "$d\files\sources" -ImagePath "$d\small.wim" -Name Small | Out-Null
Move-Item "$d\small.wim" "$d\files\sources\install.wim"
Iso "$d\other (1).iso""#;
        std::fs::write(dir.join("make.ps1"), make).unwrap();
        let ps = crate::win::windir().join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let o = std::process::Command::new(ps).args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(dir.join("make.ps1")).arg(&dir).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        for (name, code) in [("plain.iso", 90), ("other (1).iso", 91)] {
            let p = dir.join(name).display().to_string();
            assert!(is_iso(&p));
            assert_eq!(elevated_for(&check_command(true, "/verifyfile=none", Some(&p)), 300).unwrap(), code, "{name}");
            assert_eq!(elevated_for(&format!("if((Get-DiskImage -ImagePath '{p}').Attached){{exit 9}}"), 90).unwrap(), 0, "{name} is still open");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// The real store check and one real file; a full file check takes too long for CI.
    #[test]
    #[ignore = "needs administrator rights and takes minutes"]
    fn reads_the_result_of_the_real_tools() {
        if !crate::win::is_admin() {
            return;
        }
        let file = crate::win::windir().join(r"System32\kernel32.dll");
        let code = elevated_shown(&check_command(false, &format!("/verifyfile={}", file.display()), None), 1800).unwrap();
        println!("store and one file: {code} {:?}", health(code));
        assert_eq!(health(code).map(|h| h.files), Some("good"));
        // Windows Server has no restore points, so this must say so and leave the daily limit as it was.
        let limit = || winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore").and_then(|k| k.get_value::<u32, _>("SystemRestorePointCreationFrequency")).ok();
        let before = limit();
        println!("restore point: {:?}, turned on: {:?}", restore_point(false), restore_point(true));
        assert_eq!(before, limit());
    }
}
