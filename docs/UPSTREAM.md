# Upstream review and reuse policy
Use individual audited modules only, never an entire optimization bundle by default.

| Source | License at review | Candidate use | Gate |
|---|---|---|---|
| Rusty Files | MIT | fast file enumeration, treemaps, comparison and startup models | exclude elevated helper, shell replacement, previews and archives until reviewed; check security advisories |
| HyperTask | MIT | process sampling, PID plus creation-time identity checks, performance counters | fail closed on criticality/signature/identity checks; no global termination |
| Zyro Optimizer | Apache-2.0 | configuration catalog, backup and reversible settings | reject Defender disable/exclusions, memory trimming, unscoped deletion and aggressive tweaks |
| Arke | AGPL-3.0-only, additional NOTICE terms | architectural research on off-UI-thread indexing | no code integration pending license compatibility; avoid raw volume access |
| WinUtil | MIT | maintenance catalog research | independently audit every suggested action and avoid policy bypass |
| Czkawka | MIT | duplicate analysis | review paths, symlinks and file identity before modification |
| Microsoft PowerToys, WinGet | MIT | Windows API integration and app updates | verify provenance and licensing |
| Microsoft PC Manager, Zyon, File Pilot | proprietary/reference | workflow and functional inspiration | no copied proprietary assets, code or license bypass |

Security rules:
- UI has no generic shell, filesystem or network execution capability.
- All future privileged operations require a narrow, typed, approved action with identity validation, explicit user consent, logging, bounded scope and rollback where technically supported.
- Never terminate or disable endpoint security, Windows critical processes, remote management, VPN or organization-managed software.
- Validate update publisher/signature and hardware applicability; do not force driver installation.
- Keep audit data local by default. Never upload process, device or file data without explicit user opt-in.
- Pin and audit dependencies, perform static analysis, review advisories and test using isolated Windows VMs before release.
