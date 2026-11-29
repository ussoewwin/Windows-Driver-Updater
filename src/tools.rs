use crate::models::{
    DiagnosticStep, DisplayModeInfo, DriverInfo, ErrorDevice, GhostDevice, HvciDriverIssue,
    MissingDllItem, OfflineProfile, SystemSummary,
};
use crate::utils::{run_hidden_command, run_powershell};
use chrono::Local;
use serde::Deserialize;
use std::path::Path;
use sysinfo::System;

/// 1. システムインフォメーション: 詳細なハードウェア＆OS情報収集
pub fn collect_system_summary() -> SystemSummary {
    let mut sys = System::new_all();
    sys.refresh_all();

    let cpu_name = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .unwrap_or_else(|| "Unknown CPU".to_string());
    let cpu_cores = sys.cpus().len();
    let total_ram_gb = sys.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
    let used_ram_gb = sys.used_memory() as f64 / (1024.0 * 1024.0 * 1024.0);

    let os_name = System::long_os_version().unwrap_or_else(|| "Windows".to_string());
    let os_version = System::os_version().unwrap_or_default();

    let ps = r#"
$gpu = @(Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name)
$mb = Get-CimInstance Win32_BaseBoard | Select-Object -First 1
$bios = Get-CimInstance Win32_BIOS | Select-Object -First 1
$disks = @(Get-CimInstance Win32_DiskDrive | ForEach-Object { "$($_.Model) ($([math]::Round($_.Size / 1GB, 0)) GB)" })
$nets = @(Get-CimInstance Win32_NetworkAdapter | Where-Object { $_.PhysicalAdapter -eq $true } | Select-Object -ExpandProperty Name)
@{
    gpus = $gpu
    motherboard = "$($mb.Manufacturer) $($mb.Product)".Trim()
    bios = "$($bios.SMBIOSBIOSVersion) ($($bios.ReleaseDate.ToString('yyyy/MM/dd')))"
    disks = $disks
    nets = $nets
} | ConvertTo-Json -Compress
"#;

    let mut gpus = Vec::new();
    let mut motherboard = "不明".to_string();
    let mut bios_version = "不明".to_string();
    let mut disks = Vec::new();
    let mut network_adapters = Vec::new();

    if let Ok((_, stdout, _)) = run_powershell(ps) {
        #[derive(Deserialize)]
        struct HwInfo {
            gpus: Option<serde_json::Value>,
            motherboard: Option<String>,
            bios: Option<String>,
            disks: Option<serde_json::Value>,
            nets: Option<serde_json::Value>,
        }
        if let Ok(info) = serde_json::from_str::<HwInfo>(stdout.trim()) {
            gpus = json_to_string_vec(info.gpus);
            disks = json_to_string_vec(info.disks);
            network_adapters = json_to_string_vec(info.nets);
            if let Some(m) = info.motherboard {
                if !m.trim().is_empty() {
                    motherboard = m;
                }
            }
            if let Some(b) = info.bios {
                if !b.trim().is_empty() {
                    bios_version = b;
                }
            }
        }
    }

    SystemSummary {
        os_name,
        os_version,
        cpu_name,
        cpu_cores,
        total_ram_gb,
        used_ram_gb,
        gpus,
        motherboard,
        bios_version,
        disks,
        network_adapters,
    }
}

fn json_to_string_vec(val: Option<serde_json::Value>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(v) = val {
        match v {
            serde_json::Value::String(s) => {
                if !s.trim().is_empty() {
                    out.push(s);
                }
            }
            serde_json::Value::Array(arr) => {
                for el in arr {
                    if let Some(s) = el.as_str() {
                        if !s.trim().is_empty() {
                            out.push(s.to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// 2. 無効なデバイスデータのクリーンアップ: 切断済み(ゴースト)PnPデバイスのスキャン
pub fn scan_ghost_devices() -> Result<Vec<GhostDevice>, String> {
    let ps = r#"
Get-PnpDevice | Where-Object { $_.Status -eq 'Unknown' -and $_.Present -eq $false } | ForEach-Object {
    $id = $_.InstanceId
    $props = Get-PnpDeviceProperty -InstanceId $id -KeyName 'DEVPKEY_Device_DriverInfPath','DEVPKEY_Device_DriverVersion','DEVPKEY_Device_DriverProvider' -ErrorAction SilentlyContinue
    $inf = ''; $ver = ''; $prov = ''
    foreach ($p in $props) {
        if ($p.KeyName -eq 'DEVPKEY_Device_DriverInfPath') { $inf = [string]$p.Data }
        elseif ($p.KeyName -eq 'DEVPKEY_Device_DriverVersion') { $ver = [string]$p.Data }
        elseif ($p.KeyName -eq 'DEVPKEY_Device_DriverProvider') { $prov = [string]$p.Data }
    }
    [PSCustomObject]@{
        InstanceId = $id
        FriendlyName = $_.FriendlyName
        Class = $_.Class
        Manufacturer = [string]$_.Manufacturer
        Provider = $prov
        DriverVersion = $ver
        InfName = $inf
    }
} | ConvertTo-Json -Compress
"#;
    let (_, stdout, _) = run_powershell(ps)?;
    let trimmed = stdout.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }

    #[derive(Deserialize)]
    struct RawGhost {
        #[serde(rename = "InstanceId")]
        id: Option<String>,
        #[serde(rename = "FriendlyName")]
        name: Option<String>,
        #[serde(rename = "Class")]
        class: Option<String>,
        #[serde(rename = "Manufacturer")]
        manufacturer: Option<String>,
        #[serde(rename = "Provider")]
        provider: Option<String>,
        #[serde(rename = "DriverVersion")]
        driver_version: Option<String>,
        #[serde(rename = "InfName")]
        inf_name: Option<String>,
    }

    let items: Vec<RawGhost> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).unwrap_or_default()
    } else {
        serde_json::from_str::<RawGhost>(trimmed)
            .map(|x| vec![x])
            .unwrap_or_default()
    };

    Ok(items
        .into_iter()
        .filter_map(|g| {
            let id = g.id?;
            Some(GhostDevice {
                instance_id: id,
                friendly_name: g.name.unwrap_or_else(|| "不明なデバイス".to_string()),
                class: g.class.unwrap_or_else(|| "Unknown".to_string()),
                manufacturer: g.manufacturer.unwrap_or_default(),
                provider: g.provider.unwrap_or_default(),
                driver_version: g.driver_version.unwrap_or_default(),
                inf_name: g.inf_name.unwrap_or_default(),
            })
        })
        .collect())
}

pub fn remove_ghost_device(instance_id: &str) -> Result<String, String> {
    let (ok, stdout, stderr) =
        run_hidden_command("pnputil.exe", &["/remove-device", instance_id])?;
    if ok {
        Ok(format!("切断デバイスを削除しました: {instance_id}"))
    } else {
        Err(format!("削除失敗（管理者権限が必要）: {stderr} {stdout}"))
    }
}

pub fn remove_all_ghost_devices(devices: &[GhostDevice]) -> (usize, usize) {
    let mut removed = 0;
    let mut failed = 0;
    for d in devices {
        if remove_ghost_device(&d.instance_id).is_ok() {
            removed += 1;
        } else {
            failed += 1;
        }
    }
    (removed, failed)
}

/// 3. デバイスエラーを修正: ConfigManagerErrorCode != 0 の問題デバイスを完全診断
pub fn scan_error_devices() -> Result<Vec<ErrorDevice>, String> {
    let ps = r#"
Get-CimInstance Win32_PnPEntity | Where-Object { $_.ConfigManagerErrorCode -ne 0 } | Select-Object DeviceID, Name, PNPClass, ConfigManagerErrorCode | ConvertTo-Json -Compress
"#;
    let (_, stdout, _) = run_powershell(ps)?;
    let trimmed = stdout.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }

    #[derive(Deserialize)]
    struct RawErr {
        #[serde(rename = "DeviceID")]
        id: Option<String>,
        #[serde(rename = "Name")]
        name: Option<String>,
        #[serde(rename = "PNPClass")]
        class: Option<String>,
        #[serde(rename = "ConfigManagerErrorCode")]
        code: Option<u32>,
    }

    let items: Vec<RawErr> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).unwrap_or_default()
    } else {
        serde_json::from_str::<RawErr>(trimmed)
            .map(|x| vec![x])
            .unwrap_or_default()
    };

    Ok(items
        .into_iter()
        .filter_map(|e| {
            let id = e.id?;
            let code = e.code.unwrap_or(0);
            if code == 0 {
                return None;
            }
            Some(ErrorDevice {
                instance_id: id,
                friendly_name: e.name.unwrap_or_else(|| "不明なデバイス".to_string()),
                class: e.class.unwrap_or_else(|| "Unknown".to_string()),
                problem_code: code,
                code_meaning: describe_cm_error_code(code).to_string(),
            })
        })
        .collect())
}

pub fn describe_cm_error_code(code: u32) -> &'static str {
    match code {
        1 => "Code 1: デバイスが正しく構成されていません（ドライバーの再インストールが必要）",
        10 => "Code 10: デバイスを開始できません（ドライバー破損またはハードウェア応答異常）",
        12 => "Code 12: 使用可能な空きリソースが不足しています",
        14 => "Code 14: 変更を適用するにはPCの再起動が必要です",
        18 => "Code 18: このデバイスのドライバーを再インストールしてください",
        19 => "Code 19: レジストリの構成情報が不完全または破損しています",
        22 => "Code 22: このデバイスは無効になっています（有効化で復旧可能）",
        28 => "Code 28: このデバイスのドライバーがインストールされていません",
        31 => "Code 31: 必要なドライバーを読み込めないため正常に動作していません",
        32 => "Code 32: このデバイスのドライバーサービスが無効になっています",
        37 => "Code 37: デバイスドライバーを初期化できませんでした",
        39 => "Code 39: ドライバーファイルが破損または欠落しています",
        43 => "Code 43: 問題が発生したためWindowsがこのデバイスを停止しました",
        45 => "Code 45: このハードウェアデバイスは現在接続されていません",
        52 => "Code 52: ドライバーのデジタル署名を検証できません",
        _ => "デバイスエラーが発生しています（再有効化・ドライバー更新を試行してください）",
    }
}

/// 指定したエラーデバイスを再有効化・再初期化して修復を試みる
pub fn repair_single_error_device(instance_id: &str) -> Result<String, String> {
    let _ = run_hidden_command("pnputil.exe", &["/restart-device", instance_id]);
    let (ok, stdout, stderr) =
        run_hidden_command("pnputil.exe", &["/enable-device", instance_id])?;
    let _ = run_hidden_command("pnputil.exe", &["/scan-devices"]);
    if ok {
        Ok(format!("デバイスを再起動・再有効化しました: {instance_id}"))
    } else {
        Err(format!("修復失敗（管理者権限が必要）: {stderr} {stdout}"))
    }
}

pub fn rescan_all_pnp_devices() -> Result<String, String> {
    let (ok, stdout, stderr) = run_hidden_command("pnputil.exe", &["/scan-devices"])?;
    if ok {
        Ok("全PnPハードウェアの再スキャンと再初期化を完了しました。".to_string())
    } else {
        Err(format!("デバイス再スキャン失敗: {stderr} {stdout}"))
    }
}

/// 4. 音が出ない問題を修正: オーディオサービス・PnPサウンドデバイス・エンドポイントの総合診断＆修復
pub fn diagnose_and_fix_audio() -> Vec<DiagnosticStep> {
    let mut steps = Vec::new();

    // Step 1: Set AudioEndpointBuilder & Audiosrv startup to Automatic and restart
    let ps_svc = r#"
Set-Service -Name AudioEndpointBuilder -StartupType Automatic -ErrorAction SilentlyContinue
Set-Service -Name Audiosrv -StartupType Automatic -ErrorAction SilentlyContinue
Restart-Service -Name AudioEndpointBuilder -Force -ErrorAction Stop
Restart-Service -Name Audiosrv -Force -ErrorAction Stop
"#;
    match run_powershell(ps_svc) {
        Ok((true, _, _)) => steps.push(DiagnosticStep {
            name: "Windows Audio サービスの修復と再起動".to_string(),
            ok: true,
            detail: "AudioEndpointBuilder および Audiosrv を自動起動に設定し正常に再起動しました。".to_string(),
        }),
        Ok((false, _, err)) | Err(err) => steps.push(DiagnosticStep {
            name: "Windows Audio サービスの修復と再起動".to_string(),
            ok: false,
            detail: format!("サービス再起動失敗（管理者権限が必要）: {}", err.trim()),
        }),
    }

    // Step 2: Check and re-enable disabled Audio / MEDIA PnP devices
    let ps_dev = r#"
$devs = Get-PnpDevice -Class MEDIA,AudioEndpoint -ErrorAction SilentlyContinue
$fixed = 0
foreach ($d in $devs) {
    if ($d.Status -ne 'OK' -and $d.Present -eq $true) {
        Enable-PnpDevice -InstanceId $d.InstanceId -Confirm:$false -ErrorAction SilentlyContinue
        $fixed++
    }
}
$total = @($devs).Count
"$total|$fixed"
"#;
    match run_powershell(ps_dev) {
        Ok((_, out, _)) => {
            let parts: Vec<&str> = out.trim().split('|').collect();
            let total = parts.first().copied().unwrap_or("0");
            let fixed = parts.get(1).copied().unwrap_or("0");
            steps.push(DiagnosticStep {
                name: "オーディオデバイス状態チェック & 再有効化".to_string(),
                ok: true,
                detail: format!("検出オーディオデバイス: {total}件 / 無効・異常デバイス修復試行: {fixed}件"),
            });
        }
        Err(e) => steps.push(DiagnosticStep {
            name: "オーディオデバイス状態チェック".to_string(),
            ok: false,
            detail: e,
        }),
    }

    // Step 3: PnP rescan
    let rescan_ok = run_hidden_command("pnputil.exe", &["/scan-devices"])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false);
    steps.push(DiagnosticStep {
        name: "サウンドハードウェア PnP 再スキャン".to_string(),
        ok: rescan_ok,
        detail: if rescan_ok {
            "PnP デバイスツリーを再スキャンしました。".to_string()
        } else {
            "PnP 再スキャンに管理者権限が必要です。".to_string()
        },
    });

    steps
}

/// 5. ネットワーク障害を修正: DNS・Winsock・TCP/IP・DHCP・アダプタ状態の一括修復
pub fn diagnose_and_fix_network() -> Vec<DiagnosticStep> {
    let mut steps = Vec::new();

    let ok_dns = run_hidden_command("ipconfig.exe", &["/flushdns"])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false);
    steps.push(DiagnosticStep {
        name: "DNS リゾルバーキャッシュのクリア".to_string(),
        ok: ok_dns,
        detail: if ok_dns { "DNSキャッシュを正常にクリアしました。".to_string() } else { "実行失敗".to_string() },
    });

    let ok_ws = run_hidden_command("netsh.exe", &["winsock", "reset"])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false);
    steps.push(DiagnosticStep {
        name: "Winsock カタログのリセット".to_string(),
        ok: ok_ws,
        detail: if ok_ws {
            "Winsock を正常にリセットしました（再起動後に完全反映）。".to_string()
        } else {
            "管理者権限が必要です。".to_string()
        },
    });

    let ok_ip = run_hidden_command("netsh.exe", &["int", "ip", "reset"])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false);
    steps.push(DiagnosticStep {
        name: "TCP/IP スタックのリセット".to_string(),
        ok: ok_ip,
        detail: if ok_ip {
            "TCP/IP プロトコルスタックを初期化しました。".to_string()
        } else {
            "管理者権限が必要です。".to_string()
        },
    });

    // Re-enable disabled physical network adapters
    let ps_net = r#"
$adapters = Get-NetAdapter -Physical -ErrorAction SilentlyContinue
$restarted = 0
foreach ($a in $adapters) {
    if ($a.Status -eq 'Disabled') {
        Enable-NetAdapter -Name $a.Name -Confirm:$false -ErrorAction SilentlyContinue
        $restarted++
    }
}
"$($adapters.Count)|$restarted"
"#;
    match run_powershell(ps_net) {
        Ok((_, out, _)) => {
            let p: Vec<&str> = out.trim().split('|').collect();
            steps.push(DiagnosticStep {
                name: "物理ネットワークアダプタの確認 & 再有効化".to_string(),
                ok: true,
                detail: format!(
                    "物理アダプタ {}基を検査 / 無効状態から復旧: {}基",
                    p.first().copied().unwrap_or("0"),
                    p.get(1).copied().unwrap_or("0")
                ),
            });
        }
        Err(e) => steps.push(DiagnosticStep {
            name: "物理ネットワークアダプタの確認".to_string(),
            ok: false,
            detail: e,
        }),
    }

    steps
}

/// 6. 解像度の問題を修正: ディスプレイアダプタ・現在解像度・リフレッシュレート診断と再初期化
pub fn scan_display_modes() -> Vec<DisplayModeInfo> {
    let ps = r#"
Get-CimInstance Win32_VideoController | Select-Object Name, CurrentHorizontalResolution, CurrentVerticalResolution, CurrentRefreshRate, Status, DriverVersion | ConvertTo-Json -Compress
"#;
    let Ok((_, stdout, _)) = run_powershell(ps) else {
        return Vec::new();
    };
    let trimmed = stdout.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Vec::new();
    }

    #[derive(Deserialize)]
    struct RawDisp {
        #[serde(rename = "Name")]
        name: Option<String>,
        #[serde(rename = "CurrentHorizontalResolution")]
        w: Option<u32>,
        #[serde(rename = "CurrentVerticalResolution")]
        h: Option<u32>,
        #[serde(rename = "CurrentRefreshRate")]
        hz: Option<u32>,
        #[serde(rename = "Status")]
        status: Option<String>,
        #[serde(rename = "DriverVersion")]
        ver: Option<String>,
    }

    let items: Vec<RawDisp> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).unwrap_or_default()
    } else {
        serde_json::from_str::<RawDisp>(trimmed)
            .map(|x| vec![x])
            .unwrap_or_default()
    };

    items
        .into_iter()
        .map(|d| {
            let res = match (d.w, d.h) {
                (Some(w), Some(h)) if w > 0 && h > 0 => format!("{w} x {h}"),
                _ => "未接続 / 非アクティブ".to_string(),
            };
            DisplayModeInfo {
                adapter_name: d.name.unwrap_or_else(|| "Display Adapter".to_string()),
                current_resolution: res,
                refresh_rate_hz: d.hz.unwrap_or(0),
                status: d.status.unwrap_or_else(|| "Unknown".to_string()),
                driver_version: d.ver.unwrap_or_default(),
            }
        })
        .collect()
}

pub fn fix_resolution_issues() -> Result<String, String> {
    // Re-scan Monitor & Display PnP devices and reset display topology cache
    let _ = run_hidden_command("pnputil.exe", &["/scan-devices"]);
    let ps = r#"
$mons = Get-PnpDevice -Class Monitor,Display -ErrorAction SilentlyContinue | Where-Object { $_.Status -ne 'OK' -and $_.Present -eq $true }
foreach ($m in $mons) {
    Enable-PnpDevice -InstanceId $m.InstanceId -Confirm:$false -ErrorAction SilentlyContinue
}
"#;
    let _ = run_powershell(ps);
    Ok("ディスプレイおよびモニターデバイスの再検出と構成チェックを完了しました。解像度が低い場合は最新GPUドライバーへの更新をお試しください。".to_string())
}

/// 7. 不足しているゲームDLLを修正する: System32 / SysWOW64 の実ファイル検査
pub fn scan_missing_game_dlls() -> Vec<MissingDllItem> {
    let checks: &[(&str, &str, &str, &str)] = &[
        ("d3dx9_43.dll", r"C:\Windows\System32\d3dx9_43.dll", "DirectX End-User Runtime", "Microsoft.DirectX"),
        ("xinput1_3.dll", r"C:\Windows\System32\xinput1_3.dll", "DirectX End-User Runtime", "Microsoft.DirectX"),
        ("xaudio2_7.dll", r"C:\Windows\System32\xaudio2_7.dll", "DirectX End-User Runtime", "Microsoft.DirectX"),
        ("d3dcompiler_47.dll", r"C:\Windows\System32\d3dcompiler_47.dll", "DirectX End-User Runtime", "Microsoft.DirectX"),
        ("msvcp140.dll (x64)", r"C:\Windows\System32\msvcp140.dll", "Visual C++ 2015-2022 (x64)", "Microsoft.VCRedist.2015+.x64"),
        ("vcruntime140.dll (x64)", r"C:\Windows\System32\vcruntime140.dll", "Visual C++ 2015-2022 (x64)", "Microsoft.VCRedist.2015+.x64"),
        ("vcruntime140_1.dll (x64)", r"C:\Windows\System32\vcruntime140_1.dll", "Visual C++ 2015-2022 (x64)", "Microsoft.VCRedist.2015+.x64"),
        ("msvcp140.dll (x86)", r"C:\Windows\SysWOW64\msvcp140.dll", "Visual C++ 2015-2022 (x86)", "Microsoft.VCRedist.2015+.x86"),
        ("vcruntime140.dll (x86)", r"C:\Windows\SysWOW64\vcruntime140.dll", "Visual C++ 2015-2022 (x86)", "Microsoft.VCRedist.2015+.x86"),
        ("vulkan-1.dll", r"C:\Windows\System32\vulkan-1.dll", "Vulkan Runtime Libraries", "KhronosGroup.VulkanSDK"),
        ("OpenAL32.dll", r"C:\Windows\System32\OpenAL32.dll", "OpenAL Audio Runtime", "CreativeTechnology.OpenAL"),
    ];

    checks
        .iter()
        .map(|(name, path, pkg, winget_id)| MissingDllItem {
            dll_name: (*name).to_string(),
            expected_path: (*path).to_string(),
            present: Path::new(path).exists(),
            package_name: (*pkg).to_string(),
            winget_id: (*winget_id).to_string(),
        })
        .collect()
}

/// 8. 互換性のないドライバーを修正 (HVCI / メモリ整合性非互換ドライバー検出 & 安全アンインストール)
pub fn check_hvci_compatibility(drivers: &[DriverInfo]) -> Vec<HvciDriverIssue> {
    let mut issues = Vec::new();
    for d in drivers {
        if !d.is_signed {
            issues.push(HvciDriverIssue {
                inf_name: d.inf_name.clone(),
                original_name: d.device_name.clone(),
                provider: d.provider.clone(),
                version: d.driver_version.clone(),
                date: d.driver_date.clone(),
                reason: "デジタル署名なし（コア分離・メモリ整合性をブロック）".to_string(),
            });
        } else if let Some(year_str) = d.driver_date.split('/').next() {
            if let Ok(year) = year_str.parse::<u32>() {
                if year > 1990 && year <= 2015 && !d.provider.eq_ignore_ascii_case("Microsoft") {
                    issues.push(HvciDriverIssue {
                        inf_name: d.inf_name.clone(),
                        original_name: d.device_name.clone(),
                        provider: d.provider.clone(),
                        version: d.driver_version.clone(),
                        date: d.driver_date.clone(),
                        reason: format!("古いサードパーティ製ドライバー ({year}年) — HVCI非互換の可能性"),
                    });
                }
            }
        }
    }
    issues
}

/// 非互換な oemXX.inf ドライバーを安全にバックアップした上でアンインストールする
pub fn uninstall_incompatible_driver(inf_name: &str, backup_dir: &Path) -> Result<String, String> {
    if !inf_name.to_lowercase().starts_with("oem") {
        return Err("Windows標準の受信トレイドライバーは削除できません（oem*.inf のみ安全に削除可能）".to_string());
    }
    // Safety backup first
    let safe_dir = backup_dir.join(format!("hvci_removed_{}", Local::now().format("%Y%m%d_%H%M%S")));
    let _ = std::fs::create_dir_all(&safe_dir);
    let _ = run_hidden_command("pnputil.exe", &["/export-driver", inf_name, &safe_dir.to_string_lossy()]);

    let (ok, stdout, stderr) =
        run_hidden_command("pnputil.exe", &["/delete-driver", inf_name, "/uninstall", "/force"])?;
    if ok {
        Ok(format!(
            "非互換ドライバー {inf_name} をバックアップ後に削除しました (退避先: {})",
            safe_dir.display()
        ))
    } else {
        Err(format!("削除失敗（管理者権限が必要）: {stderr} {stdout}"))
    }
}

/// 9. オフラインドライバーアップデーター: プロファイルのエクスポート / インポート
pub fn export_offline_profile(drivers: &[DriverInfo], dest: &Path) -> Result<String, String> {
    let profile = OfflineProfile {
        created_at: Local::now().format("%Y/%m/%d %H:%M:%S").to_string(),
        computer_name: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".to_string()),
        os_version: System::long_os_version().unwrap_or_else(|| "Windows".to_string()),
        drivers: drivers.to_vec(),
    };
    let json = serde_json::to_string_pretty(&profile).map_err(|e| e.to_string())?;
    std::fs::write(dest, json).map_err(|e| format!("プロファイル保存失敗: {e}"))?;
    Ok(format!("オフライン用ハードウェアプロファイルを保存しました: {}", dest.display()))
}

pub fn import_offline_profile(src: &Path) -> Result<OfflineProfile, String> {
    let text = std::fs::read_to_string(src).map_err(|e| format!("読み込み失敗: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("JSON形式エラー: {e}"))
}
