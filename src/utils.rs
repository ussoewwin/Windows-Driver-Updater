use crate::models::{AppConfig, UpdateHistoryEntry};
use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Execute a command hidden (no console flash) and decode stdout/stderr cleanly (UTF-8 or CP932).
pub fn run_hidden_command(program: &str, args: &[&str]) -> Result<(bool, String, String), String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("コマンド実行失敗 ({program}): {e}"))?;

    let stdout = decode_windows_bytes(&output.stdout);
    let stderr = decode_windows_bytes(&output.stderr);
    Ok((output.status.success(), stdout, stderr))
}

/// Run a PowerShell snippet hidden with UTF-8 output enforced.
pub fn run_powershell(script: &str) -> Result<(bool, String, String), String> {
    let wrapped = format!(
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; {}",
        script
    );
    run_hidden_command(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &wrapped,
        ],
    )
}

pub fn decode_windows_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    // Strip UTF-8 BOM if present
    let slice = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };
    if let Ok(s) = std::str::from_utf8(slice) {
        return s.to_string();
    }
    let (decoded, _, _) = encoding_rs::SHIFT_JIS.decode(slice);
    decoded.into_owned()
}

/// Check if current process is running with Administrator privileges.
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Security::{
            GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut _ as *mut _,
                size,
                &mut size,
            );
            CloseHandle(token);
            ok != 0 && elevation.TokenIsElevated != 0
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Relaunch current executable with UAC elevation ("runas").
pub fn relaunch_as_admin() -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| format!("実行パス取得失敗: {e}"))?;
        let exe_str = exe.to_string_lossy();
        let script = format!(
            "Start-Process -FilePath '{}' -Verb RunAs",
            exe_str.replace('\'', "''")
        );
        let (ok, _, err) = run_powershell(&script)?;
        if ok {
            std::process::exit(0);
        } else {
            return Err(format!("管理者権限での再起動がキャンセルまたは失敗しました: {err}"));
        }
    }
    #[cfg(not(windows))]
    {
        Err("Windows環境のみ対応しています".to_string())
    }
}

/// Compare two dotted version strings (e.g., "32.0.12011.1036" vs "31.0.24002.92").
/// Returns Ordering::Greater if `a > b`.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parse_parts = |s: &str| -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    };
    let pa = parse_parts(a);
    let pb = parse_parts(b);
    let len = pa.len().max(pb.len());
    for i in 0..len {
        let va = *pa.get(i).unwrap_or(&0);
        let vb = *pb.get(i).unwrap_or(&0);
        match va.cmp(&vb) {
            std::cmp::Ordering::Equal => continue,
            other => return other,
        }
    }
    std::cmp::Ordering::Equal
}

/// Normalize various Windows driver date formats (YYYYMMDD..., YYYY/MM/DD, M/D/YYYY) to YYYY/MM/DD.
pub fn normalize_driver_date(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return "不明".to_string();
    }
    // WMI CIM_DATETIME format: 20260722000000.000000+000
    if s.len() >= 8 && s.chars().take(8).all(|c| c.is_ascii_digit()) {
        return format!("{}/{}/{}", &s[0..4], &s[4..6], &s[6..8]);
    }
    // ISO format YYYY-MM-DD
    if s.len() >= 10 && &s[4..5] == "-" && &s[7..8] == "-" {
        return format!("{}/{}/{}", &s[0..4], &s[5..7], &s[8..10]);
    }
    // M-D-YYYY or MM-DD-YYYY format from Windows Registry Control\Class DriverDate
    let dash_parts: Vec<&str> = s.split('-').collect();
    if dash_parts.len() == 3 {
        if let (Ok(m), Ok(d), Ok(y)) = (
            dash_parts[0].trim().parse::<u32>(),
            dash_parts[1].trim().parse::<u32>(),
            dash_parts[2].trim().parse::<u32>(),
        ) {
            if y > 1900 && m <= 12 && d <= 31 {
                return format!("{:04}/{:02}/{:02}", y, m, d);
            }
        }
    }
    // M/D/YYYY format from MS Update Catalog
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() == 3 {
        if let (Ok(m), Ok(d), Ok(y)) = (
            parts[0].trim().parse::<u32>(),
            parts[1].trim().parse::<u32>(),
            parts[2].trim().parse::<u32>(),
        ) {
            if y > 1900 && m <= 12 && d <= 31 {
                return format!("{:04}/{:02}/{:02}", y, m, d);
            }
        }
        // Already YYYY/MM/DD
        if let (Ok(y), Ok(m), Ok(d)) = (
            parts[0].trim().parse::<u32>(),
            parts[1].trim().parse::<u32>(),
            parts[2].trim().parse::<u32>(),
        ) {
            if y > 1900 && m <= 12 && d <= 31 {
                return format!("{:04}/{:02}/{:02}", y, m, d);
            }
        }
    }
    s.to_string()
}

pub fn config_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DriverUpdater")
        .join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    if let Ok(data) = std::fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&data) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())
}

pub fn history_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DriverUpdater")
        .join("update_history.json")
}

pub fn load_update_history() -> Vec<UpdateHistoryEntry> {
    let path = history_path();
    if let Ok(data) = std::fs::read_to_string(&path) {
        if let Ok(list) = serde_json::from_str::<Vec<UpdateHistoryEntry>>(&data) {
            return list;
        }
    }
    Vec::new()
}

pub fn save_update_history(entries: &[UpdateHistoryEntry]) -> Result<(), String> {
    let path = history_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(entries).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())
}

pub fn dir_size_bytes(path: &std::path::Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size_bytes(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

pub fn schedule_reboot(delay_secs: u32) -> Result<(), String> {
    let delay = delay_secs.to_string();
    let (ok, _, err) = run_hidden_command(
        "shutdown.exe",
        &[
            "/r",
            "/t",
            &delay,
            "/c",
            "DriverUpdater: ドライバー更新を完了するためPCを再起動します。",
        ],
    )?;
    if ok {
        Ok(())
    } else {
        Err(format!("再起動のスケジュールに失敗しました: {err}"))
    }
}
