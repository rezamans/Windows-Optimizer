//! Checks and repairs Windows' own files with Windows' own tools, and makes restore points.
use crate::win::{elevated_for, elevated_shown};
use serde::Serialize;

/// The time in every line of the log lets this read only what the run itself wrote.
const READ_LOG: &str = "$l=@(Select-String -LiteralPath ((Split-Path ([Environment]::SystemDirectory))+'\\Logs\\CBS\\CBS.log') -SimpleMatch '[SR]'|ForEach-Object{$_.Line}|Where-Object{[string]::CompareOrdinal($_,$t) -ge 0});$b=@($l|Where-Object{$_ -match 'Cannot repair member file|Could not reproject'}).Count;$g=@($l|Where-Object{$_ -match 'Repairing corrupted file|Repaired file|Repairing [1-9]'}).Count;$s=$(if(-not $l.Count){3}elseif($b -and $g){4}elseif($b){2}elseif($g){1}else{0});";

fn check_command(fix: bool, sfc: &str) -> String {
    let dism = if fix { "-RestoreHealth" } else { "-ScanHealth" };
    format!("$t=(Get-Date).ToString('yyyy-MM-dd HH:mm:ss');$i=3;Write-Host 'Windows Optimizer. Close this window to stop.';Write-Host 'Step 1 of 2: the store that Windows repairs itself from';try{{$i=[int](Repair-WindowsImage -Online -NoRestart {dism} -ErrorAction Stop).ImageHealthState}}catch{{Write-Host $_.Exception.Message}};Write-Host 'Step 2 of 2: Windows system files';& ([Environment]::SystemDirectory+'\\sfc.exe') {sfc};{READ_LOG}exit (100+10*$i+$s)")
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
pub fn windows_files(fix: bool) -> Result<Health, String> {
    let code = elevated_shown(&check_command(fix, if fix { "/scannow" } else { "/verifyonly" }), 3 * 3600)?;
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

/// Windows allows one restore point a day. That limit is lifted for this step only and put back at once.
fn point_command(enable: bool) -> String {
    let on = if enable { "Enable-ComputerRestore -Drive $d -ErrorAction Stop;" } else { "" };
    format!("$d=(Split-Path ([Environment]::SystemDirectory) -Qualifier)+'\\';$k='HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\SystemRestore';$n='SystemRestorePointCreationFrequency';$m={{[int](Get-ComputerRestorePoint -ErrorAction SilentlyContinue|Measure-Object SequenceNumber -Maximum).Maximum}};{on}$a=&$m;if(-not(Test-Path $k)){{[void](New-Item $k)}};$o=(Get-ItemProperty $k).$n;Set-ItemProperty $k $n 0 -Type DWord;try{{Checkpoint-Computer -Description 'Windows Optimizer' -RestorePointType MODIFY_SETTINGS -ErrorAction Stop}}catch{{}}finally{{if($null -eq $o){{Remove-ItemProperty $k $n}}else{{Set-ItemProperty $k $n $o -Type DWord}}}};foreach($i in 1..10){{if((&$m) -gt $a){{exit 0}};Start-Sleep 1}};exit 60")
}
/// False when Windows made none, mostly because System Protection is off.
pub fn restore_point(enable: bool) -> Result<bool, String> {
    match elevated_for(&point_command(enable), 600)? {
        0 => crate::history::add("Made a restore point".into(), vec![]).map(|_| true),
        60 => Ok(false),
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
        for c in [check_command(true, "/scannow"), check_command(false, "/verifyonly"), point_command(true), point_command(false)] {
            assert!(!c.contains(['"', '\n']) && c.len() < 6000);
        }
    }
    /// The real store check and one real file; a full file check takes too long for CI.
    #[test]
    #[ignore = "needs administrator rights and takes minutes"]
    fn reads_the_result_of_the_real_tools() {
        if !crate::win::is_admin() {
            return;
        }
        let file = crate::win::windir().join(r"System32\kernel32.dll");
        let code = elevated_shown(&check_command(false, &format!("/verifyfile={}", file.display())), 1800).unwrap();
        println!("store and one file: {code} {:?}", health(code));
        assert_eq!(health(code).map(|h| h.files), Some("good"));
        // Windows Server has no restore points, so this must say so and leave the daily limit as it was.
        let limit = || winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore").and_then(|k| k.get_value::<u32, _>("SystemRestorePointCreationFrequency")).ok();
        let before = limit();
        println!("restore point: {:?}, turned on: {:?}", restore_point(false), restore_point(true));
        assert_eq!(before, limit());
    }
}
