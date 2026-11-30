use crate::catalog::{build_http_client, resolve_catalog_download_urls};
use crate::models::{AppConfig, DriverInfo, UpdateSource};
use crate::utils::{run_hidden_command, run_powershell};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Download and install a driver update candidate safely.
pub fn install_driver_update<F>(
    driver: &DriverInfo,
    config: &AppConfig,
    cancel: &Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(f32, String),
{
    let candidate = driver
        .update
        .as_ref()
        .ok_or_else(|| "更新候補が存在しません".to_string())?;

    if cancel.load(Ordering::Relaxed) {
        return Err("ユーザーによりキャンセルされました".to_string());
    }

    match &candidate.source {
        UpdateSource::WindowsUpdate => {
            on_progress(0.2, format!("Windows Update 経由で {} を適用中...", driver.device_name));
            install_via_wua(&candidate.update_id)?;
            on_progress(1.0, format!("{} の更新が完了しました", driver.device_name));
            Ok("Windows Update 経由でインストール完了".to_string())
        }
        UpdateSource::VendorOfficial(vendor) => {
            let url = candidate
                .download_urls
                .first()
                .ok_or_else(|| format!("{vendor} 公式ダウンロードURLがありません"))?;
            let safe_id: String = candidate
                .update_id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .take(40)
                .collect();
            let work_dir = config.download_dir.join(&safe_id);
            fs::create_dir_all(&work_dir).map_err(|e| format!("作業フォルダ作成失敗: {e}"))?;
            let filename = url
                .rsplit('/')
                .next()
                .unwrap_or("driver_setup.exe")
                .split('?')
                .next()
                .unwrap_or("driver_setup.exe");
            let file_path = work_dir.join(filename);

            download_file_with_progress(url, &file_path, cancel, |p| {
                on_progress(
                    0.10 + p * 0.65,
                    format!("{vendor} 公式ドライバーをダウンロード中: {} ({:.0}%)", driver.device_name, p * 100.0),
                );
            })?;

            if cancel.load(Ordering::Relaxed) {
                return Err("ユーザーによりキャンセルされました".to_string());
            }

            on_progress(0.80, format!("{vendor} 公式インストーラをサイレント実行中..."));
            let args: &[&str] = if vendor.eq_ignore_ascii_case("NVIDIA") {
                &["-s", "-noreboot", "-noeula"]
            } else {
                &["/S", "/silent", "/quiet", "/norestart"]
            };
            let (ok, _, err) = run_hidden_command(file_path.to_str().unwrap_or_default(), args)?;
            if !ok {
                return Err(format!("{vendor} 公式インストーラ実行エラー: {err}"));
            }

            on_progress(1.0, format!("{} の更新が完了しました", driver.device_name));
            Ok(format!("{vendor} 公式パッケージからインストール完了"))
        }
        UpdateSource::MicrosoftCatalog => {
            on_progress(0.1, format!("ダウンロードURLを取得中: {}", candidate.title));
            let urls = if candidate.download_urls.is_empty() {
                resolve_catalog_download_urls(&candidate.update_id)?
            } else {
                candidate.download_urls.clone()
            };

            let url = urls
                .first()
                .ok_or_else(|| "有効なダウンロードURLが見つかりません".to_string())?;

            let safe_id: String = candidate
                .update_id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            let work_dir = config.download_dir.join(&safe_id);
            fs::create_dir_all(&work_dir).map_err(|e| format!("作業フォルダ作成失敗: {e}"))?;

            let filename = url
                .rsplit('/')
                .next()
                .unwrap_or("driver.cab")
                .split('?')
                .next()
                .unwrap_or("driver.cab");
            let file_path = work_dir.join(filename);

            download_file_with_progress(url, &file_path, cancel, |p| {
                on_progress(0.15 + p * 0.45, format!("ダウンロード中: {} ({:.0}%)", driver.device_name, p * 100.0));
            })?;

            if cancel.load(Ordering::Relaxed) {
                return Err("ユーザーによりキャンセルされました".to_string());
            }

            let extract_dir = work_dir.join("extracted");
            fs::create_dir_all(&extract_dir).map_err(|e| format!("展開フォルダ作成失敗: {e}"))?;

            on_progress(0.65, format!("パッケージを展開中: {}", filename));
            if filename.to_lowercase().ends_with(".cab") {
                extract_cab(&file_path, &extract_dir)?;
                // Pre-validate that at least one extracted .inf actually declares a matching Hardware ID
                if !verify_inf_matches_device(&extract_dir, &driver.hardware_ids) {
                    return Err(
                        "このパッケージの INF に対象デバイスの Hardware ID / SUBSYS が含まれていないためスキップしました（別OEM向けパッケージ）"
                            .to_string(),
                    );
                }
                on_progress(0.80, format!("ドライバーをインストール中 (pnputil): {}", driver.device_name));
                install_inf_directory(&extract_dir)?;
            } else {
                // Silent installer fallback for .exe/.msi
                on_progress(0.80, format!("インストーラを実行中: {}", filename));
                let (ok, _, err) = run_hidden_command(
                    file_path.to_str().unwrap_or_default(),
                    &["/S", "/silent", "/quiet", "/norestart"],
                )?;
                if !ok {
                    return Err(format!("インストーラ実行エラー: {err}"));
                }
            }

            on_progress(1.0, format!("{} の更新が完了しました", driver.device_name));
            Ok("MS Update Catalog からインストール完了".to_string())
        }
    }
}

pub fn download_file_with_progress<F>(
    url: &str,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(f32),
{
    let client = build_http_client()?;
    let mut resp = client
        .get(url)
        .send()
        .map_err(|e| format!("ダウンロード接続失敗: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTPエラー: {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut file = fs::File::create(dest).map_err(|e| format!("ファイル作成失敗: {e}"))?;
    let mut downloaded: u64 = 0;
    let mut buf = [0u8; 65536];

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("キャンセルされました".to_string());
        }
        let n = resp.read(&mut buf).map_err(|e| format!("読み込みエラー: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("書き込みエラー: {e}"))?;
        downloaded += n as u64;
        if total > 0 {
            on_progress((downloaded as f32 / total as f32).clamp(0.0, 1.0));
        }
    }
    on_progress(1.0);
    Ok(())
}

pub fn extract_cab(cab_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let cab_s = cab_path.to_string_lossy();
    let dest_s = dest_dir.to_string_lossy();
    let (ok, stdout, stderr) =
        run_hidden_command("expand.exe", &["-F:*", &cab_s, &dest_s])?;
    if !ok {
        return Err(format!("CAB展開失敗: {stderr} {stdout}"));
    }
    Ok(())
}

/// Verify that at least one extracted .inf file references one of the device's Hardware IDs.
/// Handles both UTF-8/ASCII and UTF-16LE Windows INF encodings.
fn verify_inf_matches_device(dir: &Path, hardware_ids: &[String]) -> bool {
    if hardware_ids.is_empty() {
        return true;
    }
    let hwids_upper: Vec<String> = hardware_ids
        .iter()
        .map(|h| h.trim().to_ascii_uppercase())
        .filter(|h| !h.is_empty())
        .collect();

    let mut stack = vec![dir.to_path_buf()];
    let mut saw_inf = false;
    while let Some(cur) = stack.pop() {
        let Ok(rd) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p
                .extension()
                .map(|e| e.eq_ignore_ascii_case("inf"))
                .unwrap_or(false)
            {
                saw_inf = true;
                if let Ok(bytes) = fs::read(&p) {
                    let content = decode_inf_text(&bytes).to_ascii_uppercase();
                    if hwids_upper.iter().any(|h| content.contains(h)) {
                        return true;
                    }
                }
            }
        }
    }
    !saw_inf
}

fn decode_inf_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) && bytes.len() >= 2 {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn install_inf_directory(dir: &Path) -> Result<String, String> {
    let pattern = dir.join("*.inf");
    let pattern_s = pattern.to_string_lossy();
    let (ok, stdout, stderr) = run_hidden_command(
        "pnputil.exe",
        &["/add-driver", &pattern_s, "/subdirs", "/install"],
    )?;
    // pnputil returns 0 (success) or 3010 (reboot required)
    if ok || stdout.contains("3010") || stdout.contains("再起動") || stdout.contains("reboot") {
        Ok(stdout)
    } else {
        Err(format!("pnputil インストール失敗（管理者権限が必要）: {stderr} {stdout}"))
    }
}

fn install_via_wua(update_id: &str) -> Result<(), String> {
    let safe_id = update_id.replace('\'', "");
    let ps = format!(
        r#"
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$res = $searcher.Search("IsInstalled=0 and Type='Driver'")
$toInstall = New-Object -ComObject Microsoft.Update.UpdateColl
foreach ($u in $res.Updates) {{
    if ($u.Identity.UpdateID -eq '{safe_id}') {{
        if (-not $u.EulaAccepted) {{ $u.AcceptEula() }}
        $toInstall.Add($u) | Out-Null
    }}
}}
if ($toInstall.Count -eq 0) {{ throw "対象の更新が見つかりませんでした" }}
$downloader = $session.CreateUpdateDownloader()
$downloader.Updates = $toInstall
$dlRes = $downloader.Download()
$installer = $session.CreateUpdateInstaller()
$installer.Updates = $toInstall
$instRes = $installer.Install()
if ($instRes.ResultCode -ne 2 -and $instRes.ResultCode -ne 3) {{
    throw "インストール結果コード: $($instRes.ResultCode)"
}}
"#
    );
    let (ok, _, err) = run_powershell(&ps)?;
    if ok {
        Ok(())
    } else {
        Err(format!("Windows Update インストール失敗: {err}"))
    }
}

/// Download a driver package for offline use (without installing).
/// Supports Microsoft Update Catalog (.cab/.exe/.msi) and Vendor Official direct URLs.
pub fn download_driver_package_only(
    driver: &DriverInfo,
    dest_root: &Path,
    cancel: &Arc<AtomicBool>,
) -> Result<PathBuf, String> {
    let cand = driver
        .update
        .as_ref()
        .ok_or_else(|| "更新候補がありません".to_string())?;

    let url = match &cand.source {
        UpdateSource::VendorOfficial(_) => cand
            .download_urls
            .first()
            .cloned()
            .ok_or_else(|| "ベンダー公式ダウンロードURLがありません".to_string())?,
        UpdateSource::MicrosoftCatalog => {
            let urls = if cand.download_urls.is_empty() {
                resolve_catalog_download_urls(&cand.update_id)?
            } else {
                cand.download_urls.clone()
            };
            urls.first()
                .cloned()
                .ok_or_else(|| "URLなし".to_string())?
        }
        UpdateSource::WindowsUpdate => {
            return Err("Windows Update COM 経由の更新はオフライン用個別ダウンロード対象外です".to_string());
        }
    };

    let safe_name: String = driver
        .device_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let dir = dest_root.join(&safe_name);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let filename = url
        .rsplit('/')
        .next()
        .unwrap_or("driver.cab")
        .split('?')
        .next()
        .unwrap_or("driver.cab");
    let file_path = dir.join(filename);
    download_file_with_progress(&url, &file_path, cancel, |_| {})?;

    if filename.to_ascii_lowercase().ends_with(".cab") {
        let ext_dir = dir.join("inf");
        fs::create_dir_all(&ext_dir).map_err(|e| e.to_string())?;
        extract_cab(&file_path, &ext_dir)?;
        let _ = fs::remove_file(&file_path);
        Ok(ext_dir)
    } else {
        // Record the silent-install arguments so the offline installer step can run this package later.
        let args = match &cand.source {
            UpdateSource::VendorOfficial(v) if v.eq_ignore_ascii_case("NVIDIA") => {
                "-s -noreboot -noeula"
            }
            _ => "/S /silent /quiet /norestart",
        };
        let _ = fs::write(dir.join("silent_args.txt"), args);
        Ok(file_path)
    }
}

/// Install everything in an offline package folder: INF drivers via pnputil and
/// vendor installers (.exe) that have a `silent_args.txt` next to them.
pub fn install_offline_packages(root: &Path) -> Result<String, String> {
    let mut inf_found = false;
    let mut exes: Vec<(PathBuf, Vec<String>)> = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = fs::read_dir(&cur) else {
            continue;
        };
        let mut has_args: Option<Vec<String>> = None;
        let mut local_exes: Vec<PathBuf> = Vec::new();
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if name == "silent_args.txt" {
                if let Ok(txt) = fs::read_to_string(&p) {
                    has_args = Some(txt.split_whitespace().map(ToString::to_string).collect());
                }
            } else if name.ends_with(".inf") {
                inf_found = true;
            } else if name.ends_with(".exe") {
                local_exes.push(p);
            }
        }
        if let Some(args) = has_args {
            for exe in local_exes {
                exes.push((exe, args.clone()));
            }
        }
    }

    if !inf_found && exes.is_empty() {
        return Err("指定フォルダにインストール可能なドライバーパッケージ (INF / 公式インストーラ) がありません".to_string());
    }

    let mut done = 0usize;
    let mut failures: Vec<String> = Vec::new();

    if inf_found {
        match install_inf_directory(root) {
            Ok(_) => done += 1,
            Err(e) => failures.push(e),
        }
    }
    for (exe, args) in exes {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        match run_hidden_command(exe.to_str().unwrap_or_default(), &arg_refs) {
            Ok((true, _, _)) => done += 1,
            Ok((false, _, err)) => failures.push(format!("{}: {}", exe.display(), err.trim())),
            Err(e) => failures.push(e),
        }
    }

    if failures.is_empty() {
        Ok(format!("{done} 件のパッケージをインストールしました"))
    } else {
        Err(format!(
            "成功 {done} 件 / 失敗 {} 件: {}",
            failures.len(),
            failures.join(" | ")
        ))
    }
}
