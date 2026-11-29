use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DriverStatus {
    UpToDate,
    Outdated,
    Installing,
    Updated,
    Failed(String),
    Ignored,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverUpdateCandidate {
    pub title: String,
    pub version: String,
    pub date: String,
    pub size_str: String,
    pub update_id: String,
    pub source: UpdateSource,
    pub download_urls: Vec<String>,
    pub whql_signed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateSource {
    WindowsUpdate,
    MicrosoftCatalog,
    VendorOfficial(String),
}

impl UpdateSource {
    pub fn label(&self) -> String {
        match self {
            UpdateSource::WindowsUpdate => "Windows Update".to_string(),
            UpdateSource::MicrosoftCatalog => "MS Update Catalog".to_string(),
            UpdateSource::VendorOfficial(vendor) => format!("{vendor} 公式"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInfo {
    pub device_name: String,
    pub device_class: String,
    pub manufacturer: String,
    pub provider: String,
    pub driver_version: String,
    pub driver_date: String,
    pub inf_name: String,
    pub device_id: String,
    pub hardware_ids: Vec<String>,
    pub is_signed: bool,
    pub problem_code: u32,
    pub status: DriverStatus,
    pub update: Option<DriverUpdateCandidate>,
}

impl DriverInfo {
    pub fn category_icon(&self) -> &'static str {
        let cls = self.device_class.to_lowercase();
        if cls.contains("display") || cls.contains("gpu") {
            "🖥"
        } else if cls.contains("net") || cls.contains("wifi") || cls.contains("bluetooth") {
            "🌐"
        } else if cls.contains("media") || cls.contains("audio") || cls.contains("sound") {
            "🔊"
        } else if cls.contains("usb") || cls.contains("hid") || cls.contains("keyboard") || cls.contains("mouse") {
            "🔌"
        } else if cls.contains("disk") || cls.contains("scsi") || cls.contains("hdc") || cls.contains("nvme") {
            "💾"
        } else if cls.contains("processor") || cls.contains("system") || cls.contains("chipset") {
            "⚙"
        } else {
            "🧩"
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeStatus {
    Installed,
    NotInstalled,
    UpdateAvailable,
    Installing,
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameRuntime {
    pub id: String,
    pub name: String,
    pub winget_id: String,
    pub category: String,
    pub installed_version: Option<String>,
    pub latest_hint: String,
    pub status: RuntimeStatus,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupEntry {
    pub id: String,
    pub created_at: String,
    pub path: PathBuf,
    pub driver_count: usize,
    pub size_mb: f64,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestorePointEntry {
    pub sequence_number: u32,
    pub description: String,
    pub creation_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhostDevice {
    pub instance_id: String,
    pub friendly_name: String,
    pub class: String,
    #[serde(default)]
    pub manufacturer: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub driver_version: String,
    #[serde(default)]
    pub inf_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorDevice {
    pub instance_id: String,
    pub friendly_name: String,
    pub class: String,
    pub problem_code: u32,
    pub code_meaning: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissingDllItem {
    pub dll_name: String,
    pub expected_path: String,
    pub present: bool,
    pub package_name: String,
    pub winget_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayModeInfo {
    pub adapter_name: String,
    pub current_resolution: String,
    pub refresh_rate_hz: u32,
    pub status: String,
    pub driver_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticStep {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HvciDriverIssue {
    pub inf_name: String,
    pub original_name: String,
    pub provider: String,
    pub version: String,
    pub date: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemSummary {
    pub os_name: String,
    pub os_version: String,
    pub cpu_name: String,
    pub cpu_cores: usize,
    pub total_ram_gb: f64,
    pub used_ram_gb: f64,
    pub gpus: Vec<String>,
    pub motherboard: String,
    pub bios_version: String,
    pub disks: Vec<String>,
    pub network_adapters: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryAction {
    Install,
    Update,
    Rollback,
    Uninstall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateHistoryEntry {
    pub timestamp: String,
    pub date_group: String,
    pub item_name: String,
    pub category_icon: String,
    pub action: HistoryAction,
    pub old_version: String,
    pub new_version: String,
    pub source: String,
    pub success: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineProfile {
    pub created_at: String,
    pub computer_name: String,
    pub os_version: String,
    pub drivers: Vec<DriverInfo>,
}

fn default_language() -> String {
    "Japanese".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_language")]
    pub language: String,
    pub auto_restore_point: bool,
    pub auto_backup_before_update: bool,
    pub whql_only: bool,
    pub use_windows_update: bool,
    pub use_ms_catalog: bool,
    pub use_vendor_official: bool,
    pub auto_reboot_after_update: bool,
    pub backup_dir: PathBuf,
    pub download_dir: PathBuf,
    pub ignored_device_ids: HashSet<String>,
    #[serde(default)]
    pub ignored_ghost_device_ids: HashSet<String>,
    #[serde(default)]
    pub skipped_update_ids: HashSet<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let base = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("DriverUpdater");
        Self {
            language: default_language(),
            auto_restore_point: false,
            auto_backup_before_update: false,
            whql_only: true,
            use_windows_update: true,
            use_ms_catalog: true,
            use_vendor_official: true,
            auto_reboot_after_update: false,
            backup_dir: base.join("Backups"),
            download_dir: base.join("Downloads"),
            ignored_device_ids: HashSet::new(),
            ignored_ghost_device_ids: HashSet::new(),
            skipped_update_ids: HashSet::new(),
        }
    }
}
