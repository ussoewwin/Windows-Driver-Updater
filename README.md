<p align="center">
  <img src="assets/icon.png" alt="Windows Driver Updater" width="128" height="128" />
</p>

<h1 align="center">Windows Driver Updater</h1>

<p align="center">
  <strong>A fast, ad-free, open-source Windows device driver & runtime updater built in Rust.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Language-Rust-0EA5E9?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-10B981?style=flat-square&logo=windows&logoColor=white" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/UI-Native%20egui%20(6%20Languages)-6366F1?style=flat-square" alt="egui 6 Languages" />
  <img src="https://img.shields.io/badge/License-MIT-F59E0B?style=flat-square" alt="MIT License" />
</p>

---

## Overview

**Windows Driver Updater** is a lightweight, standalone native Windows utility written in Rust that detects installed hardware drivers, checks multiple official update sources, installs WHQL-signed driver packages safely, and provides built-in system diagnostics and repair tools — with **zero ads, zero telemetry, zero bundled software, and zero nag screens**.

## Key Features

### 1. Native Hardware Discovery & Multi-Source Update Engine
- **Fast Native PnP Enumeration**: Uses Windows `SetupAPI` (`SetupDiGetClassDevsW` / `SetupDiEnumDeviceInfo`) with direct registry metadata lookup (`HKLM\SYSTEM\CurrentControlSet\Control\Class`), falling back automatically to CIM if needed.
- **3-Source Driver Matching**:
  - **Windows Update Agent (Native COM)**: Direct `IUpdateSession` / `IWindowsDriverUpdate` integration with strict Hardware ID matching.
  - **Vendor Official APIs**: Direct WHQL lookup for supported third-party hardware (e.g., NVIDIA official driver service).
  - **Microsoft Update Catalog**: Deterministic, deduplicated unique-HWID 2-stage fallback search (Specific HWID → Base `PCI\VEN_&DEV_` / `USB\VID_&PID_` / `HDAUDIO\FUNC_01&VEN_&DEV_` / `HID\VID_&PID_`) with polite concurrency and exponential backoff retry.
- **Safe Silent Installation**: Downloads `.cab` / official packages, extracts via `expand.exe`, and installs cleanly via `pnputil.exe /add-driver ... /subdirs /install`.
- **Full User Control**: Per-device ignore list, optional post-update auto-reboot, and configurable System Restore Point creation (**disabled by default**, toggleable in Settings).

### 2. Game & Application Runtime Management
- Detects installed versions via the Windows Registry and updates cleanly through official **Microsoft `winget`** repositories:
  - Visual C++ Redistributable 2013 & 2015–2022 (x64 / x86)
  - DirectX End-User Runtime
  - .NET 8 / 9 Desktop Runtime (x64)
  - Java Development Kit 21 LTS / 25 (x64)
  - Vulkan Runtime, OpenAL, and NVIDIA PhysX

### 3. System Diagnostics, Repair & Maintenance Tools
- **Driver Backup & Restore**: Full timestamped third-party driver export (`pnputil /export-driver *`) with one-click restore, plus native Windows System Restore Point creation (`srclient.dll` `SRSetRestorePointW`).
- **Audio Service Repair**: Reconfigures and restarts `AudioEndpointBuilder` & `Audiosrv`, re-enables disabled audio endpoints, and triggers PnP rescan.
- **PnP Device Error Diagnostics**: Scans all devices reporting non-zero `ConfigManagerErrorCode` (Codes 1, 10, 12, 18, 19, 22, 28, 31, 39, 43, 45, 52, etc.) with per-device restart/re-enable actions.
- **Unplugged (Ghost) Device Cleanup**: Detects non-present stale PnP device records and removes them individually or in bulk.
- **Network Stack Repair**: Flushes DNS cache, resets Winsock catalog & TCP/IP stack, and re-enables disabled physical network adapters.
- **Display Configuration Check**: Inspects display adapters, active resolution, refresh rate, and rescans Monitor/Display PnP nodes.
- **Game Runtime DLL Check**: Verifies actual presence of critical DLLs (`d3dx9_43.dll`, `xinput1_3.dll`, `msvcp140.dll`, `vcruntime140.dll`, `vulkan-1.dll`, `OpenAL32.dll`, etc.) in `System32` / `SysWOW64` and repairs missing runtimes.
- **Core Isolation (HVCI) Compatibility Check**: Identifies unsigned or legacy third-party drivers blocking Memory Integrity and safely removes `oem*.inf` packages after automatic backup.
- **Offline Update Package Workflow**: Export a hardware profile JSON on an offline PC → download all required WHQL packages on an online PC → install offline via `pnputil`.
- **Hardware Overview**: Displays OS, CPU, RAM, GPU, Motherboard, BIOS, Storage, and Physical Network Adapters.

### 4. Multi-Language Support (6 Languages)
Switch languages instantly from **Settings** (persisted automatically):
- English
- 日本語 (Japanese)
- 简体中文 (Simplified Chinese)
- 繁體中文 (Traditional Chinese)
- Français (French)
- Español (Spanish)

---

## Architecture

```text
src/
├── main.rs            # Native GUI entrypoint & embedded icon loader
├── models.rs          # Core data structures & persistent AppConfig
├── driver_scanner.rs  # Native Windows SetupAPI PnP driver enumeration + CIM fallback
├── catalog.rs         # WUA COM + deduplicated MS Update Catalog engine with retry backoff
├── vendor_catalog.rs  # 2-stage HWID normalization & vendor official API lookup
├── installer.rs       # .cab download/extraction, pnputil silent install & WUA installer
├── runtimes.rs        # Registry runtime detection & official winget updater
├── backup.rs          # pnputil driver backup/restore & native srclient.dll restore points
├── tools.rs           # Audio, Network, PnP Error, Ghost, Display, DLL, HVCI & Offline tools
├── i18n.rs            # 6-language localization tables
├── utils.rs           # Hidden process runner, elevation check, version & date normalization
└── ui/
    ├── mod.rs         # Application state & async worker event loop
    ├── theme.rs       # Deep Slate & Electric Cyan theme + CJK font loader
    └── views.rs       # Dashboard, Update List, 2-column Tools Grid & Settings views
```

---

## Building from Source

### Prerequisites
- Windows 10 / 11 (x64)
- Rust toolchain (`rustc` / `cargo`, MSVC target `x86_64-pc-windows-msvc`)

### Build
```powershell
git clone https://github.com/ussoewwin/Windows-Driver-Updater.git
cd Windows-Driver-Updater
cargo build --release
```

The standalone executable is generated at:
```text
target\release\DriverUpdater.exe
```

> **Note**: Scanning works without elevation. Driver installation, backup/restore, ghost device cleanup, and system repair actions require Administrator privileges (use the **"Restart as Admin"** button in the bottom-left sidebar or run the executable as Administrator).

---

## License

This project is licensed under the [MIT License](LICENSE).
