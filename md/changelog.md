# Changelog

All notable changes to **Windows Driver Updater** will be documented in this file.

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
