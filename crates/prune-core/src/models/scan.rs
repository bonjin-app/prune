use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Category, RiskLevel};

/// Whether a target is a single file or a directory tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    File,
    Directory,
}

/// What a target belongs to, when a provider can say.
///
/// The project artifact walker finds hundreds of directories on a real machine — 797 across 112
/// projects on the one this was measured on — and a flat list of that size cannot be judged.
/// Grouped by the project they belong to, with the date that project was last worked on, the
/// question becomes answerable: this one has not been touched in eight months and holds 11 GB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetGroup {
    /// Stable identity, normally the project's path.
    pub key: String,
    /// Short name for display.
    pub label: String,
    /// When the project was last worked on, from its version control metadata. `None` when
    /// there is nothing to read it from, which is not the same as "never".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_active_at: Option<DateTime<Utc>>,
}

/// A single removable item discovered by a provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupTarget {
    /// Stable id derived from `provider_id` + `path`. Used by the UI to refer to this target
    /// without ever sending the path back to the engine.
    pub id: String,
    pub provider_id: String,
    pub path: String,
    pub kind: TargetKind,
    pub size_bytes: u64,
    pub file_count: u64,
    pub risk: RiskLevel,
    /// Short display name, e.g. `Google Chrome` or `my-project/node_modules`.
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_at: Option<DateTime<Utc>>,
    /// `true` when the item cannot be moved to the trash (e.g. it already *is* trash).
    #[serde(default)]
    pub permanent_only: bool,
    /// What this belongs to, when the provider knows. Only the UI uses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<TargetGroup>,
    /// Set when this item is a copy of another file: it is removed only while both are still
    /// as the scan found them. The engine checks it at preview and again before removal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate_of: Option<DuplicateOf>,
}

/// The file a duplicate copy was found identical to, and what both looked like at the time.
///
/// Removing a copy is only safe while another one stays. Between the scan and the removal the
/// copy that stays can be deleted, moved or edited, and this one can be edited into something
/// unique. Length and modification time of both are compared again before anything goes; a
/// change to either refuses the removal. Content is not re-read: an edit that keeps the length
/// and restores the timestamp is beyond what this check sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateOf {
    /// The copy that stays.
    pub path: String,
    /// Its length in bytes and modification time when compared.
    pub len: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_at: Option<DateTime<Utc>>,
    /// This copy's length and modification time when compared.
    pub own_len: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_modified_at: Option<DateTime<Utc>>,
}

impl CleanupTarget {
    pub fn path_buf(&self) -> PathBuf {
        PathBuf::from(&self.path)
    }

    /// Deterministic id: FNV-1a 64 of `provider_id\0path`, hex encoded.
    pub fn make_id(provider_id: &str, path: &Path) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in provider_id
            .bytes()
            .chain(std::iter::once(0))
            .chain(path.to_string_lossy().bytes())
        {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{hash:016x}")
    }
}

/// Non-fatal problem encountered while scanning (permission denied, vanished file, …).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanIssue {
    pub path: String,
    pub message: String,
}

/// Result of a single provider run.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub provider_id: String,
    pub provider_name: String,
    pub category: Category,
    pub targets: Vec<CleanupTarget>,
    /// Everything found, protected targets included.
    pub total_bytes: u64,
    pub total_files: u64,
    /// The part of `total_bytes` held by `Protected` targets: shown so a person knows what is
    /// there, but never removable. Subtract it before calling anything reclaimable.
    #[serde(default)]
    pub protected_bytes: u64,
    pub duration_ms: u64,
    pub issues: Vec<ScanIssue>,
}

impl ScanResult {
    pub fn recompute_totals(&mut self) {
        self.total_bytes = self.targets.iter().map(|t| t.size_bytes).sum();
        self.total_files = self.targets.iter().map(|t| t.file_count).sum();
        self.protected_bytes = self
            .targets
            .iter()
            .filter(|t| t.risk == RiskLevel::Protected)
            .map(|t| t.size_bytes)
            .sum();
    }

    /// What could be removed: everything found, less what is protected.
    pub fn reclaimable_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.protected_bytes)
    }
}

/// Lifecycle of a scan session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanStatus {
    Running,
    Completed,
    Cancelled,
    Failed,
}

/// Progress event emitted while a scan runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub scan_id: String,
    pub provider_id: String,
    /// Files visited so far by this provider.
    pub scanned_files: u64,
    /// Bytes discovered so far by this provider.
    pub discovered_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_path: Option<String>,
    pub providers_done: usize,
    pub providers_total: usize,
}

/// A complete scan: one result per provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSession {
    pub id: String,
    pub status: ScanStatus,
    pub started_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<DateTime<Utc>>,
    pub results: Vec<ScanResult>,
    /// Everything found, protected targets included.
    pub total_bytes: u64,
    pub total_files: u64,
    /// The part of `total_bytes` that is protected and can never be removed.
    #[serde(default)]
    pub protected_bytes: u64,
}

impl ScanSession {
    pub fn find_target(&self, id: &str) -> Option<&CleanupTarget> {
        self.results
            .iter()
            .flat_map(|r| r.targets.iter())
            .find(|t| t.id == id)
    }

    pub fn recompute_totals(&mut self) {
        self.total_bytes = self.results.iter().map(|r| r.total_bytes).sum();
        self.total_files = self.results.iter().map(|r| r.total_files).sum();
        self.protected_bytes = self.results.iter().map(|r| r.protected_bytes).sum();
    }

    /// What could be removed: everything found, less what is protected.
    pub fn reclaimable_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.protected_bytes)
    }
}

/// Static description of a provider, for listing in the UI before any scan.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub category: Category,
    pub description: String,
    pub default_risk: RiskLevel,
    /// Whether this provider has anything to look at on the current machine.
    pub available: bool,
    /// Whether it came from the user's `providers.json` rather than from Prune.
    #[serde(default)]
    pub custom: bool,
}

#[cfg(test)]
mod reclaimable_tests {
    use super::*;

    fn target(path: &str, bytes: u64, risk: RiskLevel) -> CleanupTarget {
        CleanupTarget {
            id: CleanupTarget::make_id("p", Path::new(path)),
            provider_id: "p".into(),
            path: path.into(),
            kind: TargetKind::Directory,
            size_bytes: bytes,
            file_count: 1,
            risk,
            label: path.into(),
            description: None,
            modified_at: None,
            permanent_only: false,
            group: None,
            duplicate_of: None,
        }
    }

    fn result(targets: Vec<CleanupTarget>) -> ScanResult {
        let mut r = ScanResult {
            provider_id: "p".into(),
            provider_name: "p".into(),
            category: Category::DeveloperFiles,
            targets,
            total_bytes: 0,
            total_files: 0,
            protected_bytes: 0,
            duration_ms: 0,
            issues: vec![],
        };
        r.recompute_totals();
        r
    }

    #[test]
    fn protected_targets_are_found_but_never_reclaimable() {
        // What an inventory of AI data looks like: a cache that can go, and a history that can't.
        let r = result(vec![
            target("/h/model", 10, RiskLevel::Medium),
            target("/h/sessions", 90, RiskLevel::Protected),
        ]);
        assert_eq!(r.total_bytes, 100);
        assert_eq!(r.protected_bytes, 90);
        assert_eq!(r.reclaimable_bytes(), 10);
    }

    #[test]
    fn a_session_adds_up_what_its_results_protect() {
        let mut session = ScanSession {
            id: "s".into(),
            status: ScanStatus::Completed,
            started_at: chrono::Utc::now(),
            finished_at: None,
            results: vec![
                result(vec![target("/a", 5, RiskLevel::Safe)]),
                result(vec![target("/b", 7, RiskLevel::Protected)]),
            ],
            total_bytes: 0,
            total_files: 0,
            protected_bytes: 0,
        };
        session.recompute_totals();
        assert_eq!(session.total_bytes, 12);
        assert_eq!(session.protected_bytes, 7);
        assert_eq!(session.reclaimable_bytes(), 5);
    }

    #[test]
    fn older_data_without_the_field_reads_as_nothing_protected() {
        // Results serialised before the field existed must still load.
        let json = r#"{"providerId":"p","providerName":"p","category":"logs","targets":[],
            "totalBytes":3,"totalFiles":1,"durationMs":0,"issues":[]}"#;
        let r: ScanResult = serde_json::from_str(json).unwrap();
        assert_eq!(r.protected_bytes, 0);
        assert_eq!(r.reclaimable_bytes(), 3);
    }
}
