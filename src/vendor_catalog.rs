use crate::models::{DriverInfo, DriverUpdateCandidate, UpdateSource};
use crate::utils::{compare_versions, normalize_driver_date};
use regex::Regex;
use reqwest::blocking::Client;
use serde::Deserialize;
use std::cmp::Ordering;

/// Extract ordered HWID search queries for a third-party device:
/// 1. Specific HWID without REV (e.g. PCI\VEN_10EC&DEV_8922&SUBSYS_...)
/// 2. Base Vendor+Device ID (e.g. PCI\VEN_10EC&DEV_8922, USB\VID_0BDA&PID_B85B, HDAUDIO\FUNC_01&VEN_10EC&DEV_0897)
/// This dramatically improves third-party hardware matching over exact-only lookup.
pub fn build_fallback_hwid_queries(hwids: &[String]) -> Vec<String> {
    let mut queries = Vec::new();
    let pci_base_re = Regex::new(r"(?i)^(PCI\\VEN_[0-9A-F]{4}&DEV_[0-9A-F]{4})").unwrap();
    let usb_base_re = Regex::new(r"(?i)^(USB\\VID_[0-9A-F]{4}&PID_[0-9A-F]{4})").unwrap();
    let hid_base_re = Regex::new(r"(?i)^(HID\\VID_[0-9A-F]{4}&PID_[0-9A-F]{4})").unwrap();
    let hda_base_re =
        Regex::new(r"(?i)^(HDAUDIO\\FUNC_[0-9A-F]{2}&VEN_[0-9A-F]{4}&DEV_[0-9A-F]{4})").unwrap();
    let bth_base_re = Regex::new(r"(?i)^(BTHENUM\\\{[0-9A-F\-]+\}|BTH\\MS_BTH[A-Z0-9_]+)").unwrap();

    // Pass 1: Specific HWID (up to SUBSYS, strip &REV_xx)
    for h in hwids {
        let u = h.trim().to_ascii_uppercase();
        if u.starts_with("PCI\\VEN_")
            || u.starts_with("USB\\VID_")
            || u.starts_with("HID\\VID_")
            || u.starts_with("HDAUDIO\\")
            || (u.starts_with("SCSI\\") && u.len() >= 29)
        {
            let cleaned = strip_rev_suffix(&u);
            if !cleaned.is_empty() && !queries.contains(&cleaned) {
                queries.push(cleaned);
                break;
            }
        }
    }

    // Pass 2: Base VEN_&DEV_ / VID_&PID_ (matches official vendor generic packages)
    // NOTE: Do NOT strip SUBSYS for HDAUDIO\ devices (e.g. Realtek UAD) because their INF files
    // strictly bind to OEM SUBSYS IDs; cross-OEM packages cannot be applied by pnputil.
    for h in hwids {
        let u = h.trim().to_ascii_uppercase();
        if u.starts_with("HDAUDIO\\") {
            continue;
        }
        for re in [&pci_base_re, &usb_base_re, &hid_base_re, &hda_base_re, &bth_base_re] {
            if let Some(cap) = re.captures(&u).and_then(|c| c.get(1)) {
                let base = cap.as_str().to_string();
                if !queries.contains(&base) {
                    queries.push(base);
                }
            }
        }
    }

    // Pass 3: ACPI / HID / other vendor hardware IDs if nothing extracted yet
    if queries.is_empty() {
        for h in hwids {
            let u = h.trim().to_ascii_uppercase();
            if (u.starts_with("ACPI\\VEN_")
                || u.starts_with("HID\\VID_")
                || u.starts_with("SCSI\\")
                || u.starts_with("NVME\\"))
                && u.len() <= 60
            {
                let cleaned = strip_rev_suffix(&u);
                if !queries.contains(&cleaned) {
                    queries.push(cleaned);
                    break;
                }
            }
        }
    }

    queries.truncate(2);
    queries
}

fn strip_rev_suffix(hwid: &str) -> String {
    if let Some(pos) = hwid.find("&REV_") {
        hwid[..pos].to_string()
    } else {
        hwid.to_string()
    }
}

/// Query third-party vendor official APIs directly (currently NVIDIA Official AjaxDriverService).
pub fn query_vendor_official_update(
    client: &Client,
    drv: &DriverInfo,
    whql_only: bool,
) -> Option<DriverUpdateCandidate> {
    let is_nvidia_gpu = drv.device_class.eq_ignore_ascii_case("Display")
        && (drv.provider.to_ascii_uppercase().contains("NVIDIA")
            || drv
                .hardware_ids
                .iter()
                .any(|h| h.to_ascii_uppercase().contains("VEN_10DE")));

    if is_nvidia_gpu {
        return query_nvidia_official_driver(client, drv, whql_only);
    }

    None
}

#[derive(Deserialize)]
struct NvidiaAjaxResp {
    #[serde(rename = "IDS")]
    ids: Option<Vec<NvidiaDriverEntry>>,
}

#[derive(Deserialize)]
struct NvidiaDriverEntry {
    #[serde(rename = "downloadInfo")]
    download_info: Option<NvidiaDownloadInfo>,
}

#[derive(Deserialize)]
struct NvidiaDownloadInfo {
    #[serde(rename = "Version")]
    version: Option<String>,
    #[serde(rename = "ReleaseDateTime")]
    release_date: Option<String>,
    #[serde(rename = "DownloadURL")]
    download_url: Option<String>,
    #[serde(rename = "DownloadURLFileSize")]
    file_size: Option<String>,
    #[serde(rename = "Name")]
    name: Option<String>,
}

/// Query NVIDIA's official driver service for the latest DCH driver (Windows 10/11 64-bit),
/// selecting the matching product family (GeForce Game Ready vs RTX/Quadro Workstation vs Data Center).
fn query_nvidia_official_driver(
    client: &Client,
    drv: &DriverInfo,
    whql_only: bool,
) -> Option<DriverUpdateCandidate> {
    let name_low = drv.device_name.to_ascii_lowercase();
    let (psid, pfid) = if name_low.contains("quadro")
        || name_low.contains("rtx a")
        || name_low.contains("rtx pro")
        || name_low.contains("ada generation")
        || name_low.contains("nvs")
    {
        // NVIDIA RTX / Quadro Workstation (Desktop & Notebook unified DCH)
        (130, 1016)
    } else if name_low.contains("tesla")
        || name_low.contains("a100")
        || name_low.contains("h100")
        || name_low.contains("l40")
    {
        // NVIDIA Data Center / Tesla
        (127, 996)
    } else {
        // NVIDIA GeForce Game Ready (Desktop & Notebook unified DCH)
        (131, 1067)
    };

    // isWHQL=1 limits results to WHQL builds; isWHQL=0 lifts that limit. beta stays 0 because beta=1 returns an empty list.
    let (beta_flag, whql_flag) = if whql_only { (0, 1) } else { (0, 0) };
    let url = format!(
        "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid={psid}&pfid={pfid}&osID=135&languageCode=1041&beta={beta_flag}&isWHQL={whql_flag}&dltype=-1&dch=1&upCRD=0&qnf=0&sort1=0&numberOfResults=1"
    );
    let resp = client.get(&url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed: NvidiaAjaxResp = resp.json().ok()?;
    let info = parsed
        .ids?
        .into_iter()
        .next()?
        .download_info?;

    let nv_ver = info.version?.trim().to_string(); // e.g. "621.40"
    let dl_url = info.download_url?.trim().to_string();
    if nv_ver.is_empty() || dl_url.is_empty() {
        return None;
    }

    // Convert Windows NVIDIA driver version (e.g. "32.0.15.6636") to NVIDIA short version ("566.36") for accurate comparison
    let installed_nv_short = windows_ver_to_nvidia_short(&drv.driver_version);
    if compare_versions(&nv_ver, &installed_nv_short) != Ordering::Greater {
        return None;
    }

    let date_raw = info.release_date.unwrap_or_default();
    let date_norm = normalize_driver_date(date_raw.split_whitespace().next().unwrap_or(&date_raw));
    let clean_title = info
        .name
        .map(|n| n.replace("%20", " "))
        .unwrap_or_else(|| format!("NVIDIA GeForce Game Ready Driver {nv_ver}"));

    Some(DriverUpdateCandidate {
        title: clean_title,
        version: nv_ver,
        date: date_norm,
        size_str: info.file_size.unwrap_or_else(|| "約 700 MB".to_string()),
        update_id: format!("nvidia-whql-{}", drv.device_id),
        source: UpdateSource::VendorOfficial("NVIDIA".to_string()),
        download_urls: vec![dl_url],
        whql_signed: whql_only,
    })
}

/// Convert Windows DCH version (e.g. "32.0.15.6636") -> NVIDIA short version ("566.36").
fn windows_ver_to_nvidia_short(win_ver: &str) -> String {
    let parts: Vec<&str> = win_ver.split('.').collect();
    if parts.len() == 4 {
        let p2 = parts[2];
        let p3 = parts[3];
        if let (Some(last_digit), true) = (p2.chars().last(), p3.len() == 4) {
            return format!("{}{}.{}", last_digit, &p3[0..2], &p3[2..4]);
        }
    }
    win_ver.to_string()
}
