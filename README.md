<p align="center">
  <img src="logo.png" alt="Windows Driver Updater" width="200" height="200" />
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

<p align="center">
  <a href="md/changelog.md"><strong>📋 Changelog</strong></a> &nbsp;•&nbsp;
  <a href="https://github.com/ussoewwin/Windows-Driver-Updater/releases"><strong>🚀 Releases</strong></a>
</p>

---

## Overview

**Windows Driver Updater** is a lightweight, standalone native Windows utility written in Rust that detects installed hardware drivers, checks multiple official update sources, installs WHQL-signed driver packages safely, and provides built-in system diagnostics and repair tools — with **zero ads, zero telemetry, zero bundled software, and zero nag screens**.

---

## Usage Guide

### 1. Launch & Home Dashboard

Run `DriverUpdater.exe` (Administrator privileges are requested automatically via the embedded UAC manifest so driver installation, backup/restore, and repair tools work immediately).

<p align="center">
  <img src="png/01.png" alt="Home Dashboard" width="500" />
</p>

- **Top KPI Cards**: Shows detected driver count, available updates, verified Game DLL/Runtime status, and unplugged (ghost) PnP devices at a glance.
- **Left Sidebar**: Switch between **Scan / Update**, **Tools**, and **Settings**, view a live hardware snapshot (CPU / GPU / RAM), and confirm Administrator status.
- **View Update History** (top-right title bar): Open the chronological **Driver Update History** timeline modal from any screen to inspect past driver/runtime installations, rollbacks, and uninstallations (`%LOCALAPPDATA%\DriverUpdater\update_history.json`).
- Click the central emblem or **Scan** button to start scanning.

---

### 2. Multi-Source Driver Scan

<p align="center">
  <img src="png/02.png" alt="Scanning Progress" width="500" />
</p>

- Enumerates local PnP devices via Windows `SetupAPI` and checks updates across **Windows Update COM**, **Vendor Official APIs**, and **Microsoft Update Catalog** (2-stage HWID lookup with retry backoff).
- Real-time percentage and active query status are displayed on screen. Click **Stop** at any time to cancel a running scan.

---

### 3. Scan Results & Game Runtimes

<p align="center">
  <img src="png/03.png" alt="Scan Results and Game Runtimes" width="500" />
</p>

- Displays the total number of detected device drivers and game components, along with a direct **View Update History** link and **Rescan** button.
- Outdated drivers appear at the top with **Update Now** (batch update) or individual **Update** buttons.
- Under **Game Support**, missing or outdated runtimes (Visual C++ 2013/2015–2022, DirectX, .NET 8/9 Desktop Runtime, JDK, Vulkan, OpenAL, PhysX) can be installed or updated in one click via official Microsoft `winget` packages.
- Use the search icon (`🔍`) to filter drivers and runtimes by device name, provider, class, or INF filename.

---

### 4. Installed Drivers & Per-Device Actions (`•••`)

<p align="center">
  <img src="png/04.png" alt="Installed Drivers and Context Menu" width="500" />
</p>

Clicking the **`•••`** button on any driver row opens the per-device action menu:

| Action | Description |
|---|---|
| **Details** | Displays full driver metadata (Class, Provider, Version, Date, INF name, Digital Signature, Device ID, and Hardware IDs). |
| **Quick Repair** | Context-aware repair action matched to the device type (**Fix Network**, **Fix Audio**, **Fix Display**, or **Restart Device**). |
| **Roll Back** | Reverts the device driver to the previously installed version. |
| **Uninstall** | Removes the selected device driver package. |
| **Backup** | Exports a single-driver INF backup to your local backup directory. |
| **Ignore / Unignore Device** | Excludes the device from future update prompts (persisted in `config.json`). |
| **Export List** | Saves the full detected driver inventory as **TXT**, **CSV**, or **JSON**. |

---

### 5. Diagnostics, Repair & Maintenance Tools

<p align="center">
  <img src="png/05.png" alt="Diagnostics and Maintenance Tools" width="500" />
</p>

Open the **Tools** tab in the left sidebar to access 10 built-in utilities:

- **System Diagnostics & Repair**:
  - **Audio Service Repair**: Restarts and reconfigures `Audiosrv` / `AudioEndpointBuilder` and re-enables disabled audio endpoints.
  - **PnP Device Error Diagnostics**: Lists devices with non-zero `ConfigManagerErrorCode` and offers per-device re-enable/repair or full PnP rescan.
  - **Unplugged Device Cleanup**: Detects non-present stale PnP device records with one-click cleanup, a 6-option context menu per device, and a dedicated **Ignore as Unplugged Device** exclusion list.
  - **Network Stack Repair**: Flushes DNS, resets Winsock & TCP/IP, and re-enables disabled physical network adapters.
  - **Display Configuration Check**: Inspects display adapters, resolutions, and refresh rates and rescans display PnP nodes.
  - **Game Runtime DLL Check**: Verifies actual DLL presence in `System32` / `SysWOW64` and repairs missing packages.
- **Maintenance & Advanced Utilities**:
  - **Driver Backup & Restore**: Exports all third-party drivers (`pnputil /export-driver *`), restores saved backups, and creates/lists Windows System Restore Points (`srclient.dll`).
  - **Core Isolation (HVCI) Compatibility Check**: Detects unsigned or legacy drivers that block Memory Integrity and safely removes them after backup.
  - **Offline Update Package**: 3-step workflow (export `hardware_profile.json` offline → download WHQL packages online → batch install offline).
  - **Hardware Overview**: Displays OS, CPU, RAM, GPU, Motherboard, BIOS, Storage, and Physical Network Adapters.

---

### 6. Settings

<p align="center">
  <img src="png/06.png" alt="Settings" width="500" />
</p>

- **Language**: Switch instantaneously between Japanese, English, Simplified Chinese, Traditional Chinese, French, and Spanish.
- **Scan & Update Sources**: Enable or disable Windows Update Agent, Microsoft Update Catalog, Vendor Official APIs, and the **WHQL digitally signed drivers only** filter.
- **Safety & Backup**: Configure automatic System Restore Point creation (**disabled by default**), automatic driver backup before batch updates, and optional auto-reboot after updates complete.
- **Ignored Devices**: View the count of ignored devices and clear the ignore list in one click.

---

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

> **Note**: `DriverUpdater.exe` embeds a `requireAdministrator` UAC manifest so all driver installation, backup/restore, unplugged device cleanup, and system repair actions work out of the box.

---

## Changelog

See [md/changelog.md](md/changelog.md) for the full release history and version details.

---

## License

This project is licensed under the [MIT License](LICENSE).
