# Windows Optimizer

A small, honest maintenance app for Windows 11 (64-bit). Built with Rust and Tauri 2.

**See this PC**
- **Overview** and a live strip on every page: processor, memory, disks, network and graphics
- **Live map**: every program is a planet around the processor. Size is memory; closer, warmer and quicker is more processor use
- **Processes**: grouped by app, with icons, sorting, filters and a detail panel. End one process or a whole app. Windows, services, security and VPN processes are protected; Windows Explorer can be restarted
- **Performance, Cores, Disks, Network**: live charts, disk health, adapters and addresses
- **Specifications**: what the PC is made of, without serial numbers
- **Slow moments**: go back over the last hour and see what was busy, plus programs whose memory keeps growing. Kept in memory only
- **File or port in use**: the program behind "file is in use" or a busy port
- **Services**: start a stopped service or restart a running one. Windows asks for permission each time; security services are never restarted
- **Installed apps, Users, Events**: read-only lists. Changes are left to the matching Windows page

**Take care of it**
- **Optimize**: reversible settings, each with its effect and its cost, measured before and after. If nothing improved, the app says so
- **Cleanup**: your temporary files, browser cache, crash reports and Recycle Bin, only after you confirm
- **Startup apps** and **Drivers**: switch apps off at sign-in, and see what Windows Update offers for your hardware
- **History**: what the app did, with undo for settings

Press Ctrl+K to go to any page or running program.

## Install

Download `Windows-Optimizer-Setup.exe` from Releases. It installs for your account only and needs no administrator rights. The installer is **not code-signed yet**, so SmartScreen may warn on first run. Compare the file with `SHA256SUMS.txt`:

```powershell
Get-FileHash .\Windows-Optimizer-Setup.exe
```

## For a company

An administrator can make the app read-only on a PC. Every page still works, but nothing can be changed, cleaned or ended:

```powershell
New-Item 'HKLM:\Software\Policies\WindowsOptimizer' -Force
Set-ItemProperty 'HKLM:\Software\Policies\WindowsOptimizer' ReadOnly 1 -Type DWord
```

Sign the installer with your own certificate before a wider rollout, and test it beside your security software first. The installer is per user, so run it as the person who will use it (`/S` installs silently).

## What it never does

- It does not run as administrator. Four steps ask Windows for that right, each time and for that step only: starting a service, restarting one, ending an app that was opened as administrator, and switching a startup app for all users. It has no telemetry, account or ads
- It does not touch Defender, the firewall, Windows Update settings or group policy, and it never stops, disables or removes a service
- It does not clean the registry, trim memory or install drivers. Driver installs are left to Windows Update
- It does not open network paths when looking up a file or an icon
- It does not collect command lines. One is read only when you open that process, and it is not stored
- Cleanup is off if you start it as administrator, and it does not follow links out of the folders it cleans, and it skips the cache of browsers that are open

The app itself contacts no server. "Check Windows Update" asks Windows Update on your PC.

## Known limits

- File activity counts everything a program reads and writes, including devices. Network use per program and temperatures need administrator rights, so they are not shown
- Slow moments covers only the time the app is open
- Without administrator rights, Windows may not reveal every system program that holds a file
- Early version. Try it on a test PC first
- Startup apps installed from the Microsoft Store are changed in Windows itself
- Deleted files cannot be restored; undo covers settings only
- The values needed for undo stay in `%LOCALAPPDATA%\Windows Optimizer History` after an uninstall. Delete that folder if you no longer want them

## Develop

| Folder | What it holds |
| --- | --- |
| `engine/` | Everything the app reads or changes, with tests |
| `src-tauri/` | The window and the list of commands the interface may call |
| `ui/` | The interface: HTML, CSS and JavaScript, no build step. Open `ui/index.html` in a browser to see it with sample data |

Needs Rust 1.95 or newer (MSVC) and Node.js.

```powershell
cargo test -p engine --lib -- --include-ignored --test-threads=1
npx @tauri-apps/cli@2 dev
npx @tauri-apps/cli@2 build
```

`cargo run -p engine --example probe` prints everything the engine reads as JSON. It includes program names and paths, so look it over before sharing.

To publish: raise the version in `src-tauri/tauri.conf.json`, then run the **Build** workflow with "release" ticked.
