use crate::models::{AppConfig, DriverInfo, DriverStatus};
use crate::utils::{normalize_driver_date, run_powershell};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// Filter out virtual / pseudo Windows PnP device IDs that cannot receive standalone driver updates.
pub fn is_ignored_pseudo_device(device_id: &str, hardware_ids: &[String]) -> bool {
    const BLACK_WS: &[&str] = &[
        "ACPIAPIC",
        "ACPI\\FIXEDBUTTON",
        "DETECTEDINTERNAL\\ACPI_HAL",
        "DETECTED\\ACPI_HAL",
        "GENCDROM",
        "GENDISK",
        "UMB\\UMBUS",
    ];
    const BLACK_SW: &[&str] = &[
        "USBSTOR\\",
        "HID_DEVICE",
        "ROOT\\VOLMGR",
        "STORAGE\\VOLUME",
        "(NULL)",
    ];
    let mut values = Vec::with_capacity(hardware_ids.len() + 1);
    values.push(device_id.trim().to_ascii_uppercase());
    values.extend(hardware_ids.iter().map(|h| h.trim().to_ascii_uppercase()));
    values.iter().any(|v| {
        BLACK_WS.iter().any(|w| v == w) || BLACK_SW.iter().any(|p| v.starts_with(p))
    })
}

/// Enumerate all installed PnP drivers using native Windows SetupAPI (fast, zero-PowerShell),
/// falling back to PowerShell CIM only if native enumeration yields nothing.
pub fn scan_local_drivers(config: &AppConfig) -> Result<Vec<DriverInfo>, String> {
    #[cfg(windows)]
    {
        if let Some(mut drivers) = scan_local_drivers_native(config) {
            if !drivers.is_empty() {
                sort_drivers(&mut drivers);
                return Ok(drivers);
            }
        }
    }
    let mut fallback = scan_local_drivers_powershell(config)?;
    sort_drivers(&mut fallback);
    Ok(fallback)
}

#[cfg(windows)]
fn scan_local_drivers_native(config: &AppConfig) -> Option<Vec<DriverInfo>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_DevNode_Status, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
        SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW, SetupDiGetDeviceRegistryPropertyW,
        DIGCF_ALLCLASSES, DIGCF_PRESENT, HDEVINFO, SPDRP_CLASS, SPDRP_COMPATIBLEIDS,
        SPDRP_DEVICEDESC, SPDRP_DRIVER, SPDRP_FRIENDLYNAME, SPDRP_HARDWAREID, SPDRP_MFG,
        SP_DEVINFO_DATA,
    };
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_INSUFFICIENT_BUFFER};
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;

    struct DeviceSet(HDEVINFO);
    impl Drop for DeviceSet {
        fn drop(&mut self) {
            unsafe {
                SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }

    fn read_prop(
        set: HDEVINFO,
        info: &SP_DEVINFO_DATA,
        prop: u32,
        multi: bool,
    ) -> Option<Vec<String>> {
        let mut buf = vec![0u8; 4096];
        let mut required = 0u32;
        loop {
            let ok = unsafe {
                SetupDiGetDeviceRegistryPropertyW(
                    set,
                    info,
                    prop,
                    null_mut(),
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    &mut required,
                )
            };
            if ok != 0 {
                break;
            }
            if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER
                || (required as usize) <= buf.len()
            {
                return None;
            }
            buf.resize(required as usize, 0);
        }
        let size = (required as usize).min(buf.len());
        let wide: Vec<u16> = buf[..size]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let vals: Vec<String> = wide
            .split(|u| *u == 0)
            .filter(|s| !s.is_empty())
            .filter_map(|s| String::from_utf16(s).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if vals.is_empty() {
            None
        } else if multi {
            Some(vals)
        } else {
            Some(vec![vals.join(" ")])
        }
    }

    fn read_driver_reg(driver_key: &str) -> (String, String, String, String) {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let Ok(key) = hklm.open_subkey_with_flags(
            format!(r"SYSTEM\CurrentControlSet\Control\Class\{driver_key}"),
            KEY_READ,
        ) else {
            return (String::new(), String::new(), String::new(), String::new());
        };
        let ver: String = key.get_value("DriverVersion").unwrap_or_default();
        let date: String = key.get_value("DriverDate").unwrap_or_default();
        let inf: String = key.get_value("InfPath").unwrap_or_default();
        let prov: String = key.get_value("ProviderName").unwrap_or_default();
        (
            ver.trim().to_string(),
            date.trim().to_string(),
            inf.trim().to_string(),
            prov.trim().to_string(),
        )
    }

    let raw_set = unsafe {
        SetupDiGetClassDevsW(
            null(),
            null(),
            null_mut(),
            DIGCF_PRESENT | DIGCF_ALLCLASSES,
        )
    };
    if raw_set == 0 || raw_set == -1 {
        return None;
    }
    let set = DeviceSet(raw_set);
    // Signature lookup runs in parallel with native enumeration so it adds no extra scan time.
    let unsigned_handle = std::thread::spawn(fetch_unsigned_device_ids);

    let mut seen = HashSet::new();
    let mut drivers = Vec::new();
    let mut index = 0u32;

    loop {
        let mut info: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
        if unsafe { SetupDiEnumDeviceInfo(set.0, index, &mut info) } == 0 {
            break;
        }
        index += 1;

        let mut inst_buf = vec![0u16; 1024];
        if unsafe {
            SetupDiGetDeviceInstanceIdW(
                set.0,
                &info,
                inst_buf.as_mut_ptr(),
                inst_buf.len() as u32,
                null_mut(),
            )
        } == 0
        {
            continue;
        }
        let device_id = String::from_utf16_lossy(&inst_buf)
            .trim_end_matches('\0')
            .trim()
            .to_string();
        if device_id.is_empty() {
            continue;
        }

        let name = read_prop(set.0, &info, SPDRP_FRIENDLYNAME, false)
            .and_then(|v| v.into_iter().next())
            .or_else(|| {
                read_prop(set.0, &info, SPDRP_DEVICEDESC, false).and_then(|v| v.into_iter().next())
            })
            .unwrap_or_default();

        let driver_key = read_prop(set.0, &info, SPDRP_DRIVER, false)
            .and_then(|v| v.into_iter().next())
            .unwrap_or_default();
        if name.is_empty() || driver_key.is_empty() {
            continue;
        }

        let (version, raw_date, inf_name, provider_reg) = read_driver_reg(&driver_key);
        if version.is_empty() {
            continue;
        }

        let mut hardware_ids = read_prop(set.0, &info, SPDRP_HARDWAREID, true).unwrap_or_default();
        if let Some(compat) = read_prop(set.0, &info, SPDRP_COMPATIBLEIDS, true) {
            for cid in compat {
                if !hardware_ids.iter().any(|h| h.eq_ignore_ascii_case(&cid)) {
                    hardware_ids.push(cid);
                }
            }
        }

        if is_ignored_pseudo_device(&device_id, &hardware_ids) {
            continue;
        }

        let key_lower = device_id.to_ascii_lowercase();
        if !seen.insert(key_lower) {
            continue;
        }

        let device_class = read_prop(set.0, &info, SPDRP_CLASS, false)
            .and_then(|v| v.into_iter().next())
            .unwrap_or_else(|| "System".to_string());
        let manufacturer = read_prop(set.0, &info, SPDRP_MFG, false)
            .and_then(|v| v.into_iter().next())
            .unwrap_or_else(|| "Unknown".to_string());
        let provider = if provider_reg.is_empty() {
            manufacturer.clone()
        } else {
            provider_reg
        };

        let status = if config.ignored_device_ids.contains(&device_id) {
            DriverStatus::Ignored
        } else {
            DriverStatus::UpToDate
        };

        let mut dev_status = 0u32;
        let mut problem_code = 0u32;
        let cm_ret =
            unsafe { CM_Get_DevNode_Status(&mut dev_status, &mut problem_code, info.DevInst, 0) };
        if cm_ret != 0 {
            problem_code = 0;
        }
        let is_signed = true;

        drivers.push(DriverInfo {
            device_name: name,
            device_class,
            manufacturer,
            provider,
            driver_version: version,
            driver_date: normalize_driver_date(&raw_date),
            inf_name,
            device_id,
            hardware_ids,
            is_signed,
            problem_code,
            status,
            update: None,
        });
    }

    if let Ok(unsigned_ids) = unsigned_handle.join() {
        for d in drivers.iter_mut() {
            if unsigned_ids.contains(&d.device_id.to_ascii_uppercase()) {
                d.is_signed = false;
            }
        }
    }

    Some(drivers)
}

#[cfg(windows)]
fn fetch_unsigned_device_ids() -> HashSet<String> {
    let mut set = HashSet::new();
    let ps = r#"Get-CimInstance Win32_PnPSignedDriver -Filter "IsSigned = FALSE" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty DeviceID"#;
    if let Ok((_, stdout, _)) = run_powershell(ps) {
        for line in stdout.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                set.insert(trimmed.to_ascii_uppercase());
            }
        }
    }
    set
}

#[derive(Debug, Deserialize)]
struct RawDriverJson {
    #[serde(rename = "DeviceName")]
    device_name: Option<String>,
    #[serde(rename = "DeviceClass")]
    device_class: Option<String>,
    #[serde(rename = "Manufacturer")]
    manufacturer: Option<String>,
    #[serde(rename = "DriverProviderName")]
    provider: Option<String>,
    #[serde(rename = "DriverVersion")]
    driver_version: Option<String>,
    #[serde(rename = "DriverDate")]
    driver_date: Option<String>,
    #[serde(rename = "InfName")]
    inf_name: Option<String>,
    #[serde(rename = "DeviceID")]
    device_id: Option<String>,
    #[serde(rename = "HardWareID")]
    hardware_id: Option<String>,
    #[serde(rename = "IsSigned")]
    is_signed: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct RawPnpStatusJson {
    #[serde(rename = "InstanceId")]
    instance_id: Option<String>,
    #[serde(rename = "Problem")]
    problem: Option<u32>,
    #[serde(rename = "HardwareID")]
    hardware_ids: Option<serde_json::Value>,
}

fn scan_local_drivers_powershell(config: &AppConfig) -> Result<Vec<DriverInfo>, String> {
    let ps_script = r#"
$drivers = Get-CimInstance Win32_PnPSignedDriver | Where-Object { $_.DeviceName -and $_.DeviceID } | Select-Object DeviceName, DeviceClass, Manufacturer, DriverProviderName, DriverVersion, DriverDate, InfName, DeviceID, HardWareID, IsSigned
$pnp = @{}
try {
    Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | ForEach-Object {
        $pnp[$_.InstanceId] = @{
            InstanceId = $_.InstanceId
            Problem = [int]$_.Problem
            HardwareID = $_.HardwareID
        }
    }
} catch {}
@{
    drivers = @($drivers)
    pnp = @($pnp.Values)
} | ConvertTo-Json -Depth 4 -Compress
"#;

    let (ok, stdout, stderr) = run_powershell(ps_script)?;
    if !ok && stdout.trim().is_empty() {
        return Err(format!("ドライバー列挙に失敗しました: {stderr}"));
    }

    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    #[derive(Deserialize)]
    struct Bundle {
        drivers: Vec<RawDriverJson>,
        pnp: Vec<RawPnpStatusJson>,
    }

    let bundle: Bundle = serde_json::from_str(trimmed)
        .map_err(|e| format!("ドライバー情報JSON解析エラー: {e}"))?;

    let mut pnp_map: HashMap<String, (u32, Vec<String>)> = HashMap::new();
    for item in bundle.pnp {
        if let Some(id) = item.instance_id {
            let mut hwids = Vec::new();
            if let Some(v) = item.hardware_ids {
                match v {
                    serde_json::Value::String(s) => {
                        if !s.trim().is_empty() {
                            hwids.push(s);
                        }
                    }
                    serde_json::Value::Array(arr) => {
                        for el in arr {
                            if let Some(s) = el.as_str() {
                                if !s.trim().is_empty() {
                                    hwids.push(s.to_string());
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            pnp_map.insert(id.to_uppercase(), (item.problem.unwrap_or(0), hwids));
        }
    }

    let mut result = Vec::with_capacity(bundle.drivers.len());
    for raw in bundle.drivers {
        let device_name = raw.device_name.unwrap_or_default().trim().to_string();
        let device_id = raw.device_id.unwrap_or_default().trim().to_string();
        if device_name.is_empty() || device_id.is_empty() {
            continue;
        }

        let (problem_code, mut hwids) = pnp_map
            .get(&device_id.to_uppercase())
            .cloned()
            .unwrap_or((0, Vec::new()));

        if let Some(h) = raw.hardware_id {
            let h = h.trim().to_string();
            if !h.is_empty() && !hwids.iter().any(|x| x.eq_ignore_ascii_case(&h)) {
                hwids.insert(0, h);
            }
        }

        if is_ignored_pseudo_device(&device_id, &hwids) {
            continue;
        }

        let is_ignored = config.ignored_device_ids.contains(&device_id);
        let status = if is_ignored {
            DriverStatus::Ignored
        } else {
            DriverStatus::UpToDate
        };

        let raw_date = raw.driver_date.unwrap_or_default();
        let driver_date = parse_cim_date_or_str(&raw_date);

        result.push(DriverInfo {
            device_name,
            device_class: raw.device_class.unwrap_or_else(|| "System".to_string()),
            manufacturer: raw.manufacturer.unwrap_or_else(|| "Unknown".to_string()),
            provider: raw.provider.unwrap_or_else(|| "Unknown".to_string()),
            driver_version: raw.driver_version.unwrap_or_else(|| "0.0.0.0".to_string()),
            driver_date,
            inf_name: raw.inf_name.unwrap_or_default(),
            device_id,
            hardware_ids: hwids,
            is_signed: raw.is_signed.unwrap_or(true),
            problem_code,
            status,
            update: None,
        });
    }

    Ok(result)
}

fn sort_drivers(drivers: &mut [DriverInfo]) {
    drivers.sort_by(|a, b| {
        class_priority(&a.device_class)
            .cmp(&class_priority(&b.device_class))
            .then_with(|| a.device_name.to_lowercase().cmp(&b.device_name.to_lowercase()))
    });
}

fn class_priority(cls: &str) -> u8 {
    let c = cls.to_lowercase();
    if c.contains("display") {
        0
    } else if c.contains("net") || c.contains("bluetooth") {
        1
    } else if c.contains("media") || c.contains("audio") {
        2
    } else if c.contains("disk") || c.contains("scsi") || c.contains("hdc") {
        3
    } else if c.contains("usb") {
        4
    } else {
        5
    }
}

fn parse_cim_date_or_str(raw: &str) -> String {
    let s = raw.trim();
    if s.starts_with("/Date(") && s.ends_with(")/") {
        let inner = &s[6..s.len() - 2];
        let ms_str = inner.split(|c| c == '+' || c == '-').next().unwrap_or("");
        if let Ok(ms) = ms_str.parse::<i64>() {
            if let Some(dt) = chrono::DateTime::from_timestamp_millis(ms) {
                return dt.format("%Y/%m/%d").to_string();
            }
        }
    }
    normalize_driver_date(s)
}
