use crate::models::{BackupEntry, RestorePointEntry};
use crate::utils::{dir_size_bytes, run_hidden_command, run_powershell};
use chrono::Local;
use serde::Deserialize;
use std::fs;
use std::path::Path;

/// Export all third-party signed drivers to a timestamped backup directory using pnputil.
pub fn create_driver_backup(backup_root: &Path, note: &str) -> Result<BackupEntry, String> {
    let now = Local::now();
    let id = now.format("backup_%Y%m%d_%H%M%S").to_string();
    let target_dir = backup_root.join(&id);
    fs::create_dir_all(&target_dir).map_err(|e| format!("バックアップフォルダ作成失敗: {e}"))?;

    let target_str = target_dir.to_string_lossy();
    let (ok, stdout, stderr) =
        run_hidden_command("pnputil.exe", &["/export-driver", "*", &target_str])?;

    if !ok {
        let _ = fs::remove_dir_all(&target_dir);
        return Err(format!(
            "ドライバーのバックアップに失敗しました（管理者権限が必要）: {stderr} {stdout}"
        ));
    }

    let driver_count = count_inf_files(&target_dir);
    let size_mb = dir_size_bytes(&target_dir) as f64 / (1024.0 * 1024.0);

    let entry = BackupEntry {
        id: id.clone(),
        created_at: now.format("%Y/%m/%d %H:%M:%S").to_string(),
        path: target_dir.clone(),
        driver_count,
        size_mb,
        note: if note.is_empty() {
            "手動フルバックアップ".to_string()
        } else {
            note.to_string()
        },
    };

    let meta_path = target_dir.join("backup_meta.json");
    if let Ok(json) = serde_json::to_string_pretty(&entry) {
        let _ = fs::write(meta_path, json);
    }

    Ok(entry)
}

/// List all existing driver backups in backup_root.
pub fn list_driver_backups(backup_root: &Path) -> Vec<BackupEntry> {
    let mut entries = Vec::new();
    let Ok(rd) = fs::read_dir(backup_root) else {
        return entries;
    };

    for item in rd.flatten() {
        let p = item.path();
        if !p.is_dir() {
            continue;
        }
        let meta_path = p.join("backup_meta.json");
        if let Ok(txt) = fs::read_to_string(&meta_path) {
            if let Ok(entry) = serde_json::from_str::<BackupEntry>(&txt) {
                entries.push(entry);
                continue;
            }
        }
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        entries.push(BackupEntry {
            id: name.clone(),
            created_at: name,
            path: p.clone(),
            driver_count: count_inf_files(&p),
            size_mb: dir_size_bytes(&p) as f64 / (1024.0 * 1024.0),
            note: "ドライバーバックアップ".to_string(),
        });
    }

    entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    entries
}

/// Restore drivers from a backup directory via pnputil.
pub fn restore_driver_backup(backup_dir: &Path) -> Result<String, String> {
    let pattern = backup_dir.join("*.inf");
    let pattern_s = pattern.to_string_lossy();
    let (ok, stdout, stderr) = run_hidden_command(
        "pnputil.exe",
        &["/add-driver", &pattern_s, "/subdirs", "/install"],
    )?;
    if ok || stdout.contains("3010") {
        Ok("バックアップからドライバーを復元しました。必要に応じてPCを再起動してください。"
            .to_string())
    } else {
        Err(format!("復元に失敗しました（管理者権限が必要）: {stderr} {stdout}"))
    }
}

pub fn delete_driver_backup(backup_dir: &Path) -> Result<(), String> {
    fs::remove_dir_all(backup_dir).map_err(|e| format!("バックアップ削除失敗: {e}"))
}

/// Export a single driver package (by INF name) into a timestamped backup folder.
pub fn backup_single_driver(
    inf_name: &str,
    device_name: &str,
    backup_root: &Path,
) -> Result<String, String> {
    if inf_name.trim().is_empty() {
        return Err("このデバイスの INF 名が取得できませんでした".to_string());
    }
    let now = Local::now();
    let safe_dev: String = device_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(28)
        .collect();
    let id = format!("single_{}_{}", now.format("%Y%m%d_%H%M%S"), safe_dev);
    let target_dir = backup_root.join(&id);
    fs::create_dir_all(&target_dir).map_err(|e| format!("バックアップフォルダ作成失敗: {e}"))?;

    let target_s = target_dir.to_string_lossy();
    let (ok, stdout, stderr) =
        run_hidden_command("pnputil.exe", &["/export-driver", inf_name, &target_s])?;
    if !ok {
        let _ = fs::remove_dir_all(&target_dir);
        return Err(format!(
            "個別バックアップ失敗（サードパーティ製 oem*.inf かつ管理者権限が必要です）: {stderr} {stdout}"
        ));
    }

    let entry = BackupEntry {
        id,
        created_at: now.format("%Y/%m/%d %H:%M:%S").to_string(),
        path: target_dir.clone(),
        driver_count: count_inf_files(&target_dir),
        size_mb: dir_size_bytes(&target_dir) as f64 / (1024.0 * 1024.0),
        note: format!("個別バックアップ: {device_name} ({inf_name})"),
    };
    if let Ok(json) = serde_json::to_string_pretty(&entry) {
        let _ = fs::write(target_dir.join("backup_meta.json"), json);
    }
    Ok(format!(
        "{device_name} ({inf_name}) をバックアップしました: {}",
        target_dir.display()
    ))
}

/// Safely uninstall a device driver (auto-backs up oem*.inf before removing).
pub fn uninstall_device_driver(
    device_id: &str,
    inf_name: &str,
    device_name: &str,
    backup_root: &Path,
) -> Result<String, String> {
    if inf_name.to_lowercase().starts_with("oem") {
        let _ = backup_single_driver(inf_name, device_name, backup_root);
        let (ok, stdout, stderr) =
            run_hidden_command("pnputil.exe", &["/delete-driver", inf_name, "/uninstall"])?;
        if ok {
            return Ok(format!(
                "{device_name} ({inf_name}) を自動バックアップ後にアンインストールしました"
            ));
        }
        return Err(format!("アンインストール失敗（管理者権限が必要）: {stderr} {stdout}"));
    }

    let (ok, stdout, stderr) =
        run_hidden_command("pnputil.exe", &["/remove-device", device_id])?;
    if ok {
        Ok(format!("{device_name} のデバイスインスタンスを削除しました"))
    } else {
        Err(format!("デバイス削除失敗（管理者権限が必要）: {stderr} {stdout}"))
    }
}

/// Roll back a device driver using Windows native newdev.dll (DiRollbackDriver),
/// falling back to a matching single-device or full driver backup if Windows has no prior driver stored.
pub fn rollback_device_driver(
    device_id: &str,
    device_name: &str,
    backup_root: &Path,
) -> Result<String, String> {
    // 1. Try Windows native DiRollbackDriver (same engine as Device Manager "Roll Back Driver")
    #[cfg(windows)]
    {
        if let Ok(need_reboot) = rollback_driver_native(device_id) {
            return if need_reboot {
                Ok(format!(
                    "{device_name} のドライバーを前のバージョンに戻しました（反映にはPCの再起動が必要です）"
                ))
            } else {
                Ok(format!(
                    "{device_name} のドライバーを前のバージョンに戻しました"
                ))
            };
        }
    }

    // 2. Fallback: look for a matching single-device backup OR a full backup (never another device's single backup)
    let backups = list_driver_backups(backup_root);
    if let Some(b) = backups
        .iter()
        .find(|b| b.note.contains(device_name))
        .or_else(|| backups.iter().find(|b| b.id.starts_with("backup_")))
    {
        return restore_driver_backup(&b.path).map(|_| {
            format!(
                "バックアップ ({}) から {} のドライバーを元に戻しました",
                b.created_at, device_name
            )
        });
    }

    Err(format!(
        "{device_name} にはロールバック可能な旧バージョンも、復元用バックアップも見つかりませんでした。"
    ))
}

#[cfg(windows)]
fn rollback_driver_native(device_id: &str) -> Result<bool, String> {
    use std::ptr::{null, null_mut};
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiCreateDeviceInfoList, SetupDiDestroyDeviceInfoList, SetupDiOpenDeviceInfoW,
        HDEVINFO, SP_DEVINFO_DATA,
    };

    const ROLLBACKFLAG_NO_UI: u32 = 0x0000_0001;

    type DiRollbackDriverFn = unsafe extern "system" fn(
        HDEVINFO,
        *mut SP_DEVINFO_DATA,
        *mut std::ffi::c_void,
        u32,
        *mut i32,
    ) -> i32;

    let module = unsafe { LoadLibraryW(w!("newdev.dll")) }.map_err(|e| e.to_string())?;
    let proc = unsafe { GetProcAddress(module, s!("DiRollbackDriver")) }
        .ok_or_else(|| "DiRollbackDriver not found".to_string())?;
    let func: DiRollbackDriverFn = unsafe { std::mem::transmute(proc) };

    let hdevinfo = unsafe { SetupDiCreateDeviceInfoList(null(), null_mut()) };
    if hdevinfo == 0 || hdevinfo == -1 {
        return Err("SetupDiCreateDeviceInfoList failed".to_string());
    }

    let mut wide_id: Vec<u16> = device_id.encode_utf16().collect();
    wide_id.push(0);

    let mut dev_info: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
    dev_info.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;

    let opened = unsafe {
        SetupDiOpenDeviceInfoW(hdevinfo, wide_id.as_ptr(), null_mut(), 0, &mut dev_info)
    };
    if opened == 0 {
        unsafe {
            SetupDiDestroyDeviceInfoList(hdevinfo);
        }
        return Err("SetupDiOpenDeviceInfoW failed".to_string());
    }

    let mut need_reboot: i32 = 0;
    let ok = unsafe {
        func(
            hdevinfo,
            &mut dev_info,
            null_mut(),
            ROLLBACKFLAG_NO_UI,
            &mut need_reboot,
        )
    };
    unsafe {
        SetupDiDestroyDeviceInfoList(hdevinfo);
    }

    if ok != 0 {
        Ok(need_reboot != 0)
    } else {
        Err("DiRollbackDriver returned FALSE".to_string())
    }
}

/// Export the full scanned driver list to TXT, CSV, or JSON.
pub fn export_driver_list(
    drivers: &[crate::models::DriverInfo],
    dest: &Path,
) -> Result<String, String> {
    let ext = dest
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("txt")
        .to_ascii_lowercase();

    let content = if ext == "json" {
        serde_json::to_string_pretty(drivers).map_err(|e| e.to_string())?
    } else if ext == "csv" {
        let mut s = String::from("DeviceName,Class,Provider,Version,Date,INF,DeviceID\n");
        for d in drivers {
            let esc = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
            s.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                esc(&d.device_name),
                esc(&d.device_class),
                esc(&d.provider),
                esc(&d.driver_version),
                esc(&d.driver_date),
                esc(&d.inf_name),
                esc(&d.device_id),
            ));
        }
        s
    } else {
        let mut s = format!(
            "DriverUpdater — Installed Driver List ({})\nTotal: {} drivers\n{}\n",
            Local::now().format("%Y/%m/%d %H:%M:%S"),
            drivers.len(),
            "=".repeat(72)
        );
        for d in drivers {
            s.push_str(&format!(
                "- {} [{}]\n  Provider: {} | Version: {} | Date: {} | INF: {}\n  DeviceID: {}\n",
                d.device_name,
                d.device_class,
                d.provider,
                d.driver_version,
                d.driver_date,
                d.inf_name,
                d.device_id
            ));
        }
        s
    };

    fs::write(dest, content).map_err(|e| format!("エクスポート失敗: {e}"))?;
    Ok(format!("ドライバーリストを保存しました: {}", dest.display()))
}

/// Create a Windows System Restore Point via native srclient.dll (SRSetRestorePointW),
/// falling back to PowerShell Checkpoint-Computer if needed.
pub fn create_system_restore_point(description: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        if create_restore_point_native(description).is_ok() {
            return Ok(format!("システムの復元ポイント「{description}」を作成しました (srclient)"));
        }
    }

    let safe_desc = description.replace('\'', "");
    let ps = format!(
        "Enable-ComputerRestore -Drive 'C:\\' -ErrorAction SilentlyContinue; Checkpoint-Computer -Description '{safe_desc}' -RestorePointType 'MODIFY_SETTINGS' -ErrorAction Stop"
    );
    let (ok, _, stderr) = run_powershell(&ps)?;
    if ok {
        Ok(format!("システムの復元ポイント「{description}」を作成しました"))
    } else {
        Err(format!(
            "復元ポイント作成失敗（管理者権限およびシステムの保護が有効である必要があります）: {}",
            stderr.trim()
        ))
    }
}

#[cfg(windows)]
fn create_restore_point_native(description: &str) -> Result<(), String> {
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    #[repr(C)]
    struct RestorePointInfo {
        event_type: u32,
        restore_point_type: u32,
        sequence_number: i64,
        description: [u16; 256],
    }

    #[repr(C)]
    struct StateManagerStatus {
        status: u32,
        sequence_number: i64,
    }

    type SrSetRestorePointFn = unsafe extern "system" fn(
        *const RestorePointInfo,
        *mut StateManagerStatus,
    ) -> i32;

    let module = unsafe { LoadLibraryW(w!("srclient.dll")) }.map_err(|e| e.to_string())?;
    let proc = unsafe { GetProcAddress(module, s!("SRSetRestorePointW")) }
        .ok_or_else(|| "SRSetRestorePointW not found".to_string())?;
    let func: SrSetRestorePointFn = unsafe { std::mem::transmute(proc) };

    let mut wide: Vec<u16> = description.encode_utf16().take(63).collect();
    wide.push(0);

    let mut info = RestorePointInfo {
        event_type: 100,        // BEGIN_SYSTEM_CHANGE
        restore_point_type: 12, // MODIFY_SETTINGS
        sequence_number: 0,
        description: [0; 256],
    };
    for (slot, ch) in info.description.iter_mut().zip(wide) {
        *slot = ch;
    }

    let mut status = StateManagerStatus {
        status: 1,
        sequence_number: 0,
    };

    let ok = unsafe { func(&info, &mut status) };
    if ok != 0 && status.status == 0 {
        Ok(())
    } else {
        Err(format!("SRSetRestorePointW failed (status={})", status.status))
    }
}

/// List existing Windows System Restore Points.
pub fn list_system_restore_points() -> Vec<RestorePointEntry> {
    let ps = r#"
try {
    Get-ComputerRestorePoint -ErrorAction Stop | Select-Object SequenceNumber, Description, CreationTime | ConvertTo-Json -Compress
} catch {
    "[]"
}
"#;
    let Ok((_, stdout, _)) = run_powershell(ps) else {
        return Vec::new();
    };
    let trimmed = stdout.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return Vec::new();
    }

    #[derive(Deserialize)]
    struct RawRp {
        #[serde(rename = "SequenceNumber")]
        seq: Option<u32>,
        #[serde(rename = "Description")]
        desc: Option<String>,
        #[serde(rename = "CreationTime")]
        time: Option<String>,
    }

    let items: Vec<RawRp> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).unwrap_or_default()
    } else {
        serde_json::from_str::<RawRp>(trimmed)
            .map(|x| vec![x])
            .unwrap_or_default()
    };

    items
        .into_iter()
        .map(|r| RestorePointEntry {
            sequence_number: r.seq.unwrap_or(0),
            description: r.desc.unwrap_or_default(),
            creation_time: crate::utils::normalize_driver_date(&r.time.unwrap_or_default()),
        })
        .collect()
}

fn count_inf_files(dir: &Path) -> usize {
    let mut count = 0;
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                count += count_inf_files(&p);
            } else if p
                .extension()
                .map(|ext| ext.eq_ignore_ascii_case("inf"))
                .unwrap_or(false)
            {
                count += 1;
            }
        }
    }
    count
}
