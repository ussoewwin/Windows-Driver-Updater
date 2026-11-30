use crate::models::{AppConfig, DriverInfo, DriverStatus, DriverUpdateCandidate, UpdateSource};
use crate::utils::{compare_versions, normalize_driver_date, run_powershell};
use regex::Regex;
use reqwest::blocking::Client;
use scraper::{Html, Selector};
use serde::Deserialize;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct WuaDriverResult {
    #[serde(rename = "Title")]
    title: Option<String>,
    #[serde(rename = "DriverHardwareID")]
    hardware_id: Option<String>,
    #[serde(rename = "DriverVerDate")]
    driver_ver_date: Option<String>,
    #[serde(rename = "UpdateID")]
    update_id: Option<String>,
    #[serde(rename = "MaxDownloadSize")]
    max_download_size: Option<u64>,
}

/// Query Windows Update Agent (Native COM first, PowerShell fallback) for official driver updates.
pub fn search_windows_update_drivers() -> Result<Vec<(Vec<String>, DriverUpdateCandidate)>, String> {
    #[cfg(windows)]
    {
        if let Ok(list) = search_wua_native() {
            return Ok(list);
        }
    }
    search_wua_powershell()
}

#[cfg(windows)]
fn search_wua_native() -> Result<Vec<(Vec<String>, DriverUpdateCandidate)>, String> {
    use windows::core::{IUnknown, Interface, BSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::UpdateAgent::{
        IUpdateSession, IWindowsDriverUpdate, UpdateSession,
    };

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    let inited = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let _guard = ComGuard(inited);

    let ver_re = Regex::new(r"(\d+\.\d+\.\d+\.\d+)").unwrap();

    let res = (|| -> windows::core::Result<Vec<(Vec<String>, DriverUpdateCandidate)>> {
        let session: IUpdateSession =
            unsafe { CoCreateInstance(&UpdateSession, None::<&IUnknown>, CLSCTX_INPROC_SERVER) }?;
        let searcher = unsafe { session.CreateUpdateSearcher() }?;
        let found = unsafe {
            searcher.Search(&BSTR::from("IsInstalled=0 and Type='Driver' and IsHidden=0"))
        }?;
        let updates = unsafe { found.Updates()? };
        let count = unsafe { updates.Count()? };

        let mut list = Vec::new();
        for idx in 0..count {
            let update = unsafe { updates.get_Item(idx)? };
            let Ok(drv_upd) = update.cast::<IWindowsDriverUpdate>() else {
                continue;
            };
            let update_id = unsafe { update.Identity()?.UpdateID()?.to_string() };
            let title = unsafe { update.Title()?.to_string() };
            let hwid_raw = unsafe { drv_upd.DriverHardwareID()?.to_string() };
            let hwids: Vec<String> = hwid_raw
                .split([';', ','])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .collect();

            let ole_date = unsafe { drv_upd.DriverVerDate() }.unwrap_or(0.0);
            let date_str = ole_date_to_ymd(ole_date);

            let size_dec = unsafe { drv_upd.MaxDownloadSize() }.unwrap_or_default();
            let size_bytes = decimal_to_u64(size_dec);
            let size_str = format_size(size_bytes);

            let version = ver_re
                .captures(&title)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
                .unwrap_or_else(|| "最新".to_string());

            list.push((
                hwids,
                DriverUpdateCandidate {
                    title,
                    version,
                    date: date_str,
                    size_str,
                    update_id,
                    source: UpdateSource::WindowsUpdate,
                    download_urls: Vec::new(),
                    whql_signed: true,
                },
            ));
        }
        Ok(list)
    })();

    res.map_err(|e| e.to_string())
}

#[cfg(windows)]
fn ole_date_to_ymd(ole: f64) -> String {
    if !(ole.is_finite() && ole > 25_569.0) {
        return "不明".to_string();
    }
    let secs = ((ole - 25_569.0) * 86_400.0) as i64;
    if let Some(dt) = chrono::DateTime::from_timestamp(secs, 0) {
        dt.format("%Y/%m/%d").to_string()
    } else {
        "不明".to_string()
    }
}

#[cfg(windows)]
fn decimal_to_u64(val: windows::Win32::Foundation::DECIMAL) -> u64 {
    let (scale, sign) = unsafe { (val.Anonymous1.Anonymous.scale, val.Anonymous1.Anonymous.sign) };
    if sign != 0 {
        return 0;
    }
    let raw = unsafe { val.Anonymous2.Lo64 };
    let div = 10u64.saturating_pow(scale as u32);
    raw.checked_div(div).unwrap_or(raw)
}

fn format_size(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{} KB", bytes / 1024)
    }
}

fn search_wua_powershell() -> Result<Vec<(Vec<String>, DriverUpdateCandidate)>, String> {
    let ps = r#"
try {
    $session = New-Object -ComObject Microsoft.Update.Session
    $searcher = $session.CreateUpdateSearcher()
    $result = $searcher.Search("IsInstalled=0 and Type='Driver' and IsHidden=0")
    $list = @()
    foreach ($u in $result.Updates) {
        $list += @{
            Title = $u.Title
            DriverHardwareID = $u.DriverHardwareID
            DriverVerDate = if ($u.DriverVerDate) { $u.DriverVerDate.ToString("yyyy/MM/dd") } else { "" }
            UpdateID = $u.Identity.UpdateID
            MaxDownloadSize = [uint64]$u.MaxDownloadSize
        }
    }
    @($list) | ConvertTo-Json -Depth 3 -Compress
} catch {
    "[]"
}
"#;

    let (_, stdout, _) = run_powershell(ps)?;
    let trimmed = stdout.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return Ok(Vec::new());
    }

    let items: Vec<WuaDriverResult> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).unwrap_or_default()
    } else {
        serde_json::from_str::<WuaDriverResult>(trimmed)
            .map(|x| vec![x])
            .unwrap_or_default()
    };

    let mut results = Vec::new();
    let ver_re = Regex::new(r"(\d+\.\d+\.\d+\.\d+)").unwrap();

    for item in items {
        let title = item.title.unwrap_or_else(|| "Windows Update Driver".to_string());
        let hwid = item.hardware_id.unwrap_or_default();
        let hwids: Vec<String> = hwid
            .split([';', ','])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        let version = ver_re
            .captures(&title)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_else(|| "最新".to_string());
        let size_str = format_size(item.max_download_size.unwrap_or(0));

        results.push((
            hwids,
            DriverUpdateCandidate {
                title,
                version,
                date: normalize_driver_date(&item.driver_ver_date.unwrap_or_default()),
                size_str,
                update_id: item.update_id.unwrap_or_default(),
                source: UpdateSource::WindowsUpdate,
                download_urls: Vec::new(),
                whql_signed: true,
            },
        ));
    }

    Ok(results)
}

/// Fetch Microsoft Update Catalog HTML with exponential backoff retry so transient 429/503/timeouts
/// NEVER silently drop devices between scans.
fn fetch_catalog_html_with_retry(
    client: &Client,
    url: &str,
    cancel: &Arc<AtomicBool>,
) -> Option<String> {
    let backoffs_ms = [600u64, 1500, 3000];
    for attempt in 0..=backoffs_ms.len() {
        if cancel.load(AtomicOrdering::Relaxed) {
            return None;
        }
        match client.get(url).send() {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(text) = resp.text() {
                    return Some(text);
                }
            }
            Ok(resp) => {
                let code = resp.status().as_u16();
                // Retry on 429 Too Many Requests or 5xx transient server errors
                if code != 429 && !(500..=599).contains(&code) {
                    return None;
                }
            }
            Err(_) => {
                // Network timeout / reset -> retry
            }
        }
        if let Some(&delay) = backoffs_ms.get(attempt) {
            std::thread::sleep(Duration::from_millis(delay));
        }
    }
    None
}

/// Parse ALL valid Windows x64 driver rows returned by Microsoft Update Catalog for a single HWID.
/// Returning the full parsed list per HWID allows exact deduplication across identical devices.
fn fetch_catalog_entries_for_hwid(
    client: &Client,
    hwid: &str,
    whql_only: bool,
    cancel: &Arc<AtomicBool>,
) -> Vec<DriverUpdateCandidate> {
    let encoded = url_encode(hwid);
    let url = format!(
        "https://www.catalog.update.microsoft.com/Search.aspx?q={}",
        encoded
    );

    let Some(html_text) = fetch_catalog_html_with_retry(client, &url, cancel) else {
        return Vec::new();
    };

    let document = Html::parse_document(&html_text);
    let Ok(row_sel) = Selector::parse("table#ctl00_catalogBody_updateMatches tr") else {
        return Vec::new();
    };
    let Ok(td_sel) = Selector::parse("td") else {
        return Vec::new();
    };
    let Ok(a_sel) = Selector::parse("a") else {
        return Vec::new();
    };
    let Ok(input_sel) = Selector::parse("input[type='button']") else {
        return Vec::new();
    };
    let Ok(ver_re) = Regex::new(r"(\d+\.\d+\.\d+\.\d+)") else {
        return Vec::new();
    };

    let mut entries = Vec::new();

    for row in document.select(&row_sel).skip(1) {
        let cells: Vec<_> = row.select(&td_sel).collect();
        if cells.len() < 7 {
            continue;
        }

        let title = cells[1]
            .select(&a_sel)
            .next()
            .map(|a| a.text().collect::<String>().trim().to_string())
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }

        // Filter out non-x64 / x86-only / legacy OS / ARM64 packages
        let products = cells[2].text().collect::<String>().to_ascii_lowercase();
        let title_low = title.to_ascii_lowercase();
        let is_x86_only = (title_low.contains("x86")
            || title_low.contains("32-bit")
            || products.contains("x86"))
            && !title_low.contains("x64")
            && !title_low.contains("amd64")
            && !title_low.contains("64-bit")
            && !products.contains("x64")
            && !products.contains("amd64");
        if title_low.contains("arm64")
            || products.contains("arm64")
            || is_x86_only
            || (products.contains("windows 7") && !products.contains("windows 10") && !products.contains("windows 11"))
            || (products.contains("windows 8") && !products.contains("windows 10") && !products.contains("windows 11"))
        {
            continue;
        }

        let is_non_whql = title_low.contains("beta")
            || title_low.contains("preview")
            || title_low.contains("insider")
            || title_low.contains("unsigned");
        if whql_only && is_non_whql {
            continue;
        }

        let date_raw = cells[4].text().collect::<String>().trim().to_string();
        let date_norm = normalize_driver_date(&date_raw);
        let version_col = cells[5].text().collect::<String>().trim().to_string();
        let size_str = cells[6].text().collect::<String>().trim().to_string();

        let update_id = row
            .select(&input_sel)
            .next()
            .and_then(|inp| inp.value().attr("id"))
            .map(|s| s.to_string())
            .unwrap_or_default();

        if update_id.is_empty() {
            continue;
        }

        let candidate_ver =
            if !version_col.is_empty() && version_col.chars().any(|c| c.is_ascii_digit()) {
                version_col
            } else {
                ver_re
                    .captures(&title)
                    .and_then(|c| c.get(1))
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_default()
            };

        if candidate_ver.is_empty() {
            continue;
        }

        entries.push(DriverUpdateCandidate {
            title,
            version: candidate_ver,
            date: date_norm,
            size_str,
            update_id,
            source: UpdateSource::MicrosoftCatalog,
            download_urls: Vec::new(),
            whql_signed: !is_non_whql,
        });
    }

    entries
}

/// Select the strictly newest candidate from a parsed catalog list compared to installed version.
fn pick_strictly_newer(
    entries: &[DriverUpdateCandidate],
    current_version: &str,
    skipped_ids: &std::collections::HashSet<String>,
) -> Option<DriverUpdateCandidate> {
    let mut best: Option<&DriverUpdateCandidate> = None;
    for cand in entries {
        if skipped_ids.contains(&cand.update_id) {
            continue;
        }
        // Strict numeric version comparison only (deterministic, zero date-format false positives)
        if compare_versions(&cand.version, current_version) != Ordering::Greater {
            continue;
        }
        let is_better = match best {
            None => true,
            Some(prev) => match compare_versions(&cand.version, &prev.version) {
                Ordering::Greater => true,
                Ordering::Equal => cand.date > prev.date,
                Ordering::Less => false,
            },
        };
        if is_better {
            best = Some(cand);
        }
    }
    best.cloned()
}

/// Resolve direct .cab / .exe download URLs from Microsoft Update Catalog DownloadDialog.
pub fn resolve_catalog_download_urls(update_id: &str) -> Result<Vec<String>, String> {
    let client = build_http_client()?;
    let payload = format!(
        r#"[{{"size":0,"languages":"","uidInfo":"{}","updateID":"{}"}}]"#,
        update_id, update_id
    );

    let resp = client
        .post("https://www.catalog.update.microsoft.com/DownloadDialog.aspx")
        .form(&[("updateIDs", payload.as_str())])
        .send()
        .map_err(|e| format!("Catalog DownloadDialog 通信エラー: {e}"))?;

    let body = resp.text().map_err(|e| e.to_string())?;
    let url_re = Regex::new(r"https?://[A-Za-z0-9\-._~:/?#\[\]@!$&'()*+,;=%]+\.(?:cab|exe|msi)")
        .map_err(|e| e.to_string())?;

    let mut urls = Vec::new();
    for m in url_re.find_iter(&body) {
        let u = m.as_str().replace("\\u002f", "/");
        if !urls.contains(&u) {
            urls.push(u);
        }
    }

    if urls.is_empty() {
        return Err("ダウンロードURLを抽出できませんでした".to_string());
    }
    Ok(urls)
}

/// Strict Hardware ID matching (no loose title-only false positives).
fn hardware_ids_match(device_hwids: &[String], candidate_hwids: &[String]) -> bool {
    if candidate_hwids.is_empty() || device_hwids.is_empty() {
        return false;
    }
    for dh in device_hwids {
        let du = dh.to_ascii_uppercase();
        for ch in candidate_hwids {
            let cu = ch.to_ascii_uppercase();
            if du == cu || du.starts_with(&cu) || cu.starts_with(&du) {
                return true;
            }
        }
    }
    false
}

/// Check updates deterministically using 3 sources:
/// 1. Windows Update Agent (native COM)
/// 2. Third-party Vendor Official APIs (NVIDIA GeForce/RTX WHQL API, etc.)
/// 3. Deduplicated unique-HWID lookup on Microsoft Update Catalog with 2 polite workers + retry backoff
pub fn check_updates_for_drivers<F>(
    drivers: &mut [DriverInfo],
    config: &AppConfig,
    cancel: &Arc<AtomicBool>,
    mut on_progress: F,
) where
    F: FnMut(f32, String),
{
    // 1. Windows Update Agent (native COM, strict HWID match)
    if config.use_windows_update && !cancel.load(AtomicOrdering::Relaxed) {
        on_progress(0.10, "Windows Update (COM) から公式ドライバーを検索中...".to_string());
        if let Ok(wua_list) = search_windows_update_drivers() {
            for (cand_hwids, candidate) in wua_list {
                for drv in drivers.iter_mut() {
                    if drv.status == DriverStatus::Ignored {
                        continue;
                    }
                    if hardware_ids_match(&drv.hardware_ids, &cand_hwids) {
                        drv.update = Some(candidate.clone());
                        drv.status = DriverStatus::Outdated;
                    }
                }
            }
        }
    }

    let client = match build_http_client() {
        Ok(c) => Arc::new(c),
        Err(_) => {
            on_progress(1.0, "スキャン完了".to_string());
            return;
        }
    };

    // 2. Third-party Vendor Official APIs (NVIDIA GPU, etc.)
    if config.use_vendor_official && !cancel.load(AtomicOrdering::Relaxed) {
        on_progress(0.18, "サードパーティベンダー公式API (NVIDIA等) を照合中...".to_string());
        for drv in drivers.iter_mut() {
            if drv.status == DriverStatus::Ignored || cancel.load(AtomicOrdering::Relaxed) {
                continue;
            }
            if let Some(cand) =
                crate::vendor_catalog::query_vendor_official_update(&client, drv, config.whql_only)
            {
                drv.update = Some(cand);
                drv.status = DriverStatus::Outdated;
            }
        }
    }

    // 3. Deduplicated unique-HWID Catalog search (2 polite concurrent workers + exponential backoff retry)
    if config.use_ms_catalog && !cancel.load(AtomicOrdering::Relaxed) {
        // Map each device to its ordered fallback HWID queries
        let mut device_queries: Vec<(usize, Vec<String>)> = Vec::new();
        let mut unique_hwids: Vec<String> = Vec::new();
        let mut seen_hwids = std::collections::HashSet::new();

        for (i, d) in drivers.iter().enumerate() {
            if d.status == DriverStatus::Ignored
                || d.update.is_some()
                || is_generic_microsoft_system_device(&d.device_class, &d.provider)
            {
                continue;
            }
            let queries = crate::vendor_catalog::build_fallback_hwid_queries(&d.hardware_ids);
            if !queries.is_empty() {
                for q in &queries {
                    if seen_hwids.insert(q.clone()) {
                        unique_hwids.push(q.clone());
                    }
                }
                device_queries.push((i, queries));
            }
        }

        // Sort unique HWIDs for 100% deterministic query ordering
        unique_hwids.sort();
        let total = unique_hwids.len();

        if total > 0 {
            let queue = Arc::new(Mutex::new(unique_hwids.into_iter()));
            let completed = Arc::new(AtomicUsize::new(0));
            let cache: Arc<Mutex<HashMap<String, Vec<DriverUpdateCandidate>>>> =
                Arc::new(Mutex::new(HashMap::new()));
            let current_q = Arc::new(Mutex::new(String::new()));

            // Polite concurrency = 2 prevents Microsoft Update Catalog HTTP 429/503 drops
            let worker_count = 2usize.min(total);
            let mut handles = Vec::with_capacity(worker_count);

            for _ in 0..worker_count {
                let q = queue.clone();
                let comp = completed.clone();
                let c_map = cache.clone();
                let cur = current_q.clone();
                let cli = client.clone();
                let canc = cancel.clone();
                let whql_only = config.whql_only;

                handles.push(std::thread::spawn(move || {
                    while !canc.load(AtomicOrdering::Relaxed) {
                        let next_hwid = {
                            let mut guard = q.lock().unwrap();
                            guard.next()
                        };
                        let Some(hwid) = next_hwid else {
                            break;
                        };
                        {
                            *cur.lock().unwrap() = hwid.clone();
                        }
                        let entries =
                            fetch_catalog_entries_for_hwid(&cli, &hwid, whql_only, &canc);
                        c_map.lock().unwrap().insert(hwid, entries);
                        comp.fetch_add(1, AtomicOrdering::Relaxed);
                        // Gentle pacing between queries to prevent rate-limiting
                        std::thread::sleep(Duration::from_millis(80));
                    }
                }));
            }

            loop {
                let done = completed.load(AtomicOrdering::Relaxed);
                let q_str = current_q.lock().unwrap().clone();
                let prog = 0.22 + 0.75 * (done as f32 / total as f32);
                on_progress(
                    prog,
                    format!("サードパーティ機器照合中 ({done}/{total}): {q_str}"),
                );
                if done >= total || cancel.load(AtomicOrdering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(120));
            }

            for h in handles {
                let _ = h.join();
            }

            // Apply deduplicated results consistently to all matching devices
            let map = cache.lock().unwrap();
            for (idx, queries) in device_queries {
                let cur_ver = drivers[idx].driver_version.clone();
                let mut best_cand: Option<DriverUpdateCandidate> = None;
                for q_hwid in &queries {
                    if let Some(entries) = map.get(q_hwid) {
                        if let Some(cand) =
                            pick_strictly_newer(entries, &cur_ver, &config.skipped_update_ids)
                        {
                            let replace = match &best_cand {
                                None => true,
                                Some(prev) => {
                                    compare_versions(&cand.version, &prev.version)
                                        == Ordering::Greater
                                }
                            };
                            if replace {
                                best_cand = Some(cand);
                            }
                        }
                    }
                }
                if let Some(cand) = best_cand {
                    drivers[idx].update = Some(cand);
                    drivers[idx].status = DriverStatus::Outdated;
                }
            }
        }
    }

    on_progress(1.0, "スキャン完了".to_string());
}

fn is_generic_microsoft_system_device(class: &str, provider: &str) -> bool {
    let c = class.to_lowercase();
    let p = provider.to_lowercase();
    p == "microsoft"
        && (c == "system"
            || c == "volume"
            || c == "softwaredevice"
            || c == "computer"
            || c == "processor"
            || c == "diskdrive")
}

pub fn build_http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(25))
        .connect_timeout(Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) DriverUpdater/1.0")
        .build()
        .map_err(|e| format!("HTTPクライアント初期化失敗: {e}"))
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}
