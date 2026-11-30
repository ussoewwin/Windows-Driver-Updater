# Changelog

All notable changes to **Windows Driver Updater** will be documented in this file.

---

## [v1.0.1](https://github.com/ussoewwin/Windows-Driver-Updater/releases/tag/v1.0.1) (2026-12-01)

Bug fixes and accuracy improvements across hardware scanning, driver rollback, offline packaging, runtime detection, and vendor API lookup.

- **Release Notes**: [v1.0.1 Release Notes](https://github.com/ussoewwin/Windows-Driver-Updater/releases/tag/v1.0.1)

### Fixes & Improvements
- **Real Signature & Device Error Code Detection**: Retrieve actual PnP `problem_code` via `CM_Get_DevNode_Status` and verify driver digital signatures in parallel with SetupAPI enumeration so HVCI unsigned checks and device details reflect real system state.
- **Native Driver Rollback & Safe Fallback**: Implemented Windows `newdev.dll` (`DiRollbackDriver`) rollback and restricted fallback restoration strictly to backups matching the target device.
- **Offline Update Package Workflow**: Added non-blocking background enumeration in Step 1 when un-scanned, enabled Vendor Official `.exe` downloads (`silent_args.txt`) in Step 2, and updated Step 3 to install both INF drivers and vendor `.exe` packages.
- **WHQL-Only Setting Integration**: Connected `whql_only` configuration to NVIDIA Official API (`isWHQL=1/0`, `beta=0`) and Microsoft Update Catalog filtering.
- **JDK 21 / 25 Detection Accuracy**: Restricted JDK detection to `JDK` / `Development Kit` entries (excluding JRE) with matching major version `21` or `25`.
- **HVCI Diagnostics List Refresh**: Automatically remove uninstalled `oem*.inf` drivers from the HVCI issue list upon completion.
- **Settings UI Readability**: Improved checkbox label contrast (`TEXT_PRIMARY`) in the Settings view.
- **x86-Only Catalog Package Exclusion**: Filtered out 32-bit/x86-only packages lacking `x64` / `amd64` / `64-bit` identifiers from Microsoft Update Catalog results.
- **NVIDIA Product Family Lookup**: Dynamically select GeForce Game Ready, RTX / Quadro Workstation, or Data Center / Tesla endpoints based on the detected GPU instead of a fixed ID.
- **Single-Click Scan Responsiveness**: Prevented the silent startup ghost-device scan (`GhostDevicesLoaded`) from clearing active scan state and scheduled an immediate UI repaint on busy transitions so clicking **Scan** starts reliably on the first click.

---

## [v1.0.0](https://github.com/ussoewwin/Windows-Driver-Updater/releases/tag/v1.0.0) (2026-11-30)

Initial public release of **Windows Driver Updater** — a fast, ad-free, open-source Windows device driver & runtime updater built in Rust.

- **Release Notes**: [v1.0.0 Release Notes](https://github.com/ussoewwin/Windows-Driver-Updater/releases/tag/v1.0.0)

### Highlights
- Native Windows `SetupAPI` PnP hardware discovery with 3-source update matching (Windows Update COM, Vendor Official APIs, Microsoft Update Catalog 2-stage HWID lookup) and safe WHQL installation via `pnputil`.
- Game & application runtime management via official Microsoft `winget` (Visual C++, DirectX, .NET 8/9, JDK, Vulkan, OpenAL, PhysX).
- Per-device `•••` context menu (Details, device-specific quick repair, Roll Back, Uninstall, Single-driver Backup, Ignore/Unignore, Export List in TXT/CSV/JSON).
- Persistent **Driver Update History** timeline modal (`update_history.json`).
- 10 built-in diagnostics, repair, and maintenance utilities (Audio, PnP Device Errors, Unplugged Device Cleanup with dedicated ignore list, Network Stack, Display, Game DLLs, Driver Backup & System Restore Points, HVCI Compatibility, Offline Update Package, Hardware Overview).
- 6-language UI (English, Japanese, Simplified Chinese, Traditional Chinese, French, Spanish) with embedded `requireAdministrator` UAC manifest.
