# Windows Optimizer
A local-first Windows health, performance, driver inventory and maintenance platform.

**Development baseline v0.1.0. Not production-ready.** The approved concept uses a distinctive dark violet/cyan desktop interface, with a Rust/Tauri backend. No gaming features, automatic cleanup, forced driver updates, security disabling or process termination are included.

## Implemented
- CPU and memory sampling, detected drive capacity, aggregate adapter throughput, and a live chart.
- Read-only process inventory (PID, name, CPU and memory).
- Bounded read-only local temporary-file scan.
- Installed Windows driver inventory from Win32_PnPSignedDriver, requested explicitly by the user.
- Health assessment with observations and explainable recommendations, not an invented score.
- UI navigation and clearly labeled planned modules.

The driver inventory does not yet discover or install updates. A recent-looking date does not establish compatibility. Next: official Microsoft Windows Update and OEM sources, signature/rank checks, user approval and supported rollback.

## Development
Install Rust stable (Windows MSVC), Microsoft C++ Build Tools and WebView2 as described in the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).
From the repository root:
```powershell
cd src-tauri
cargo run
```
The interface uses no package manager or CDN. Opening ui/index.html by itself shows the offline layout, never simulated live metrics. Windows CI builds and tests the project and makes a development executable available as a workflow artifact when successful.

## Safety
No administrator privileges are requested, no system configuration is modified, and no telemetry is sent. The only shell invocation is a fixed, read-only PowerShell hardware inventory query with timeout and bounded output. System and process information are displayed locally only. A temporary-file scan is an estimate; no deletion is implemented.

## Roadmap
1. Validate the read-only diagnostic build on Windows 10/11.
2. Add startup inventory and protected process policies.
3. Build official driver discovery and software updates.
4. Add independently reviewed, explicit-confirmation maintenance actions, rollback and audit history.
5. Security review, dependency auditing, benchmark and signed release.

Upstream materials are references only at this stage. See docs/UPSTREAM.md. No third-party optimizer source is copied into this baseline. License for the project's own code is not selected yet; do not publish this private repository without the owner's decision.
