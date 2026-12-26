use serde::{Deserialize,Serialize};
use std::{io::Read,process::{Command,Stdio},time::{Duration,Instant}};
#[derive(Serialize,Deserialize)]
#[serde(rename_all="PascalCase")]
pub struct Driver {
    pub device_name: Option<String>,pub manufacturer:Option<String>,pub driver_version:Option<String>,
    pub inf_name:Option<String>,pub is_signed:Option<bool>,pub device_class:Option<String>
}
const CAP:usize=4*1024*1024;
const QUERY:&str=r#"[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); $ErrorActionPreference='Stop'; @(Get-CimInstance -ClassName Win32_PnPSignedDriver | Where-Object {$_.DeviceName} | Select-Object DeviceName,Manufacturer,DriverVersion,InfName,IsSigned,DeviceClass) | ConvertTo-Json -Depth 3 -Compress"#;
fn read_bounded(mut stream:impl Read)->Result<Vec<u8>,String>{
    let mut bytes=Vec::new();let mut buf=[0u8;8192];let mut overflow=false;
    loop{let n=stream.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}if bytes.len()+n<=CAP{bytes.extend_from_slice(&buf[..n])}else{overflow=true}}
    if overflow{Err("Inventory exceeded output limit".into())}else{Ok(bytes)}
}
fn decode(bytes:&[u8])->Result<Vec<Driver>,String>{
    if bytes.iter().all(|b|b.is_ascii_whitespace()){return Ok(Vec::new())}
    let json:serde_json::Value=serde_json::from_slice(bytes).map_err(|_|"Invalid inventory response")?;
    if json.is_null(){return Ok(Vec::new())}
    if json.is_array(){serde_json::from_value(json).map_err(|_|"Invalid driver records".into())}
    else{serde_json::from_value(json).map(|x|vec![x]).map_err(|_|"Invalid driver record".into())}
}
pub fn inventory()->Result<Vec<Driver>,String>{
    if !cfg!(windows){return Err("Windows required".into())}
    let exe=std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows system directory unavailable")?).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    let mut cmd=Command::new(exe);
    cmd.args(["-NoProfile","-NonInteractive","-Command",QUERY]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)] {use std::os::windows::process::CommandExt;cmd.creation_flags(0x08000000);}
    let mut child=cmd.spawn().map_err(|_|"Unable to start driver inventory")?;
    let stdout=child.stdout.take().ok_or("No inventory output")?;
    let reader=std::thread::spawn(move||read_bounded(stdout));
    let start=Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let bytes=reader.join().map_err(|_|"Inventory reader failed")??;
                if !status.success(){return Err("Windows driver inventory failed".into())}
                return decode(&bytes)
            }
            Ok(None) if start.elapsed()<Duration::from_secs(30) => std::thread::sleep(Duration::from_millis(100)),
            _ => {let _=child.kill();let _=child.wait();let _=reader.join();return Err("Driver inventory timed out or failed".into())}
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn handles_array_and_single(){let d=br#"{"DeviceName":"Example","IsSigned":true}"#;assert_eq!(decode(d).unwrap().len(),1);assert_eq!(decode(b"[]").unwrap().len(),0);}
    #[test] fn rejects_bad_json(){assert!(decode(b"not json").is_err());}
}
