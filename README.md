# Windows Optimizer

A small, honest maintenance app for Windows 11 (64-bit). Built with Rust and Tauri 2.

- **Home and Performance**: live processor, memory, drive and network readings
- **Optimize**: reversible settings, each with its effect and its cost, measured before and after. If nothing improved, the app says so
- **Cleanup**: your temporary files, browser cache, crash reports and Recycle Bin, only after you confirm
- **Startup apps**: switch apps off at sign-in without removing them
- **Drivers**: what is installed, and what Windows Update offers for your hardware
- **Processes**: search and end apps. Windows, services, security and VPN processes are protected
- **History**: what the app did, with undo for settings

## Install

Download `Windows-Optimizer-Setup.exe` from Releases. It installs for your account only and needs no administrator rights. The installer is **not code-signed yet**, so SmartScreen may warn on first run. Compare the file with `SHA256SUMS.txt`:

```powershell
Get-FileHash .\Windows-Optimizer-Setup.exe
```

## What it never does

- It does not run as administrator, and it has no telemetry, account or ads
- It does not touch Defender, the firewall, Windows Update settings, group policy or services
- It does not clean the registry, trim memory or install drivers. Driver installs are left to Windows Update
- Cleanup is off if you start it as administrator, and it does not follow links out of the folders it cleans, and it skips the cache of browsers that are open

The app itself contacts no server. "Check Windows Update" asks Windows Update on your PC.

## Known limits

- Early version. Try it on a test PC first
- Startup apps installed from the Microsoft Store, and apps that start for all users, are changed in Windows itself
- Deleted files cannot be restored; undo covers settings only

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
