//! OS specific knowledge, hidden behind [`PlatformService`].
//!
//! Everything above this module (providers, safety, UI) must be OS agnostic and ask the
//! platform for well-known directories instead of hard-coding them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::models::Platform;
use crate::Result;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub mod generic;
pub mod sandbox;
pub mod startup_approved;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

/// The Windows rules for which folders belong to an application, compiled everywhere.
///
/// They decide what an uninstall offers to delete and they are plain path logic, so they are
/// tested on every machine rather than only on the platform they run on. Windows is built in CI
/// but is never exercised by hand during development here, which is exactly why this half of it
/// should not be the untested half.
#[cfg(not(target_os = "windows"))]
#[path = "windows/rules.rs"]
pub mod windows_rules;

/// Which uninstall command Windows applications may be offered, and what is refused before it
/// reaches `cmd.exe`. Compiled everywhere for the reason above.
#[cfg(not(target_os = "windows"))]
#[path = "windows/uninstaller.rs"]
pub mod windows_uninstaller;

/// Well-known user directories for the current OS. Missing directories are simply `None`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownPaths {
    pub home: PathBuf,
    /// Per-user cache root (`~/Library/Caches`, `%LOCALAPPDATA%`).
    pub user_cache: Option<PathBuf>,
    /// Per-user log root (`~/Library/Logs`).
    pub user_logs: Option<PathBuf>,
    /// Per-user application data (`~/Library/Application Support`, `%APPDATA%`).
    pub app_support: Option<PathBuf>,
    /// Local (non-roaming) application data. Same as `app_support` on macOS.
    pub local_app_data: Option<PathBuf>,
    pub temp: PathBuf,
    pub trash: Option<PathBuf>,
    pub downloads: Option<PathBuf>,
    /// Directories that commonly hold source code checkouts. Only existing ones are listed.
    pub project_roots: Vec<PathBuf>,
}

/// Paths the safety layer must refuse to touch.
#[derive(Debug, Clone, Default)]
pub struct ProtectedPaths {
    /// Roots Prune is *allowed* to delete inside. Everything else is refused.
    pub allowed_roots: Vec<PathBuf>,
    /// Exact paths that must never be removed themselves (but children may be).
    pub exact: Vec<PathBuf>,
    /// Whole trees that must never be touched, including all descendants.
    pub trees: Vec<PathBuf>,
    /// Directories whose *direct* `.app` children may be removed (macOS `/Applications`,
    /// `~/Applications`) even though they are outside `allowed_roots` or inside a protected
    /// tree. Only the bundle itself qualifies, never the directory or anything inside a bundle.
    pub app_bundle_roots: Vec<PathBuf>,
}

/// Installed application (Phase 6 – Uninstaller).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationInfo {
    /// Stable id derived from the path (macOS) or registry key (Windows).
    pub id: String,
    pub name: String,
    /// Bundle path (macOS) or install location (Windows, may be empty).
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// `CFBundleIdentifier` on macOS; the registry key name on Windows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    /// `None` until measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Where the entry came from: `applications`, `user_applications`, `registry`.
    pub source: String,
    /// Apple / Microsoft system component. Listed but never removable.
    pub is_system: bool,
    /// Windows: the vendor uninstaller command line. `None` on macOS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uninstall_command: Option<String>,
}

/// Kind of data an application leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppDataKind {
    Application,
    Caches,
    ApplicationSupport,
    Preferences,
    Logs,
    Containers,
    SavedState,
    WebKit,
    HttpStorages,
    LaunchAgents,
    ApplicationScripts,
    CrashReports,
    LocalAppData,
    RoamingAppData,
}

impl AppDataKind {
    pub fn label(self) -> &'static str {
        match self {
            AppDataKind::Application => "Application",
            AppDataKind::Caches => "Caches",
            AppDataKind::ApplicationSupport => "Application Support",
            AppDataKind::Preferences => "Preferences",
            AppDataKind::Logs => "Logs",
            AppDataKind::Containers => "Containers",
            AppDataKind::SavedState => "Saved State",
            AppDataKind::WebKit => "WebKit Storage",
            AppDataKind::HttpStorages => "HTTP Storage",
            AppDataKind::LaunchAgents => "Launch Agents",
            AppDataKind::ApplicationScripts => "Application Scripts",
            AppDataKind::CrashReports => "Crash Reports",
            AppDataKind::LocalAppData => "Local App Data",
            AppDataKind::RoamingAppData => "Roaming App Data",
        }
    }

    /// Default risk of removing this kind of data.
    pub fn risk(self) -> crate::models::RiskLevel {
        use crate::models::RiskLevel::*;
        match self {
            AppDataKind::Application => Medium,
            AppDataKind::Caches
            | AppDataKind::Logs
            | AppDataKind::SavedState
            | AppDataKind::WebKit
            | AppDataKind::HttpStorages
            | AppDataKind::CrashReports => Safe,
            AppDataKind::Preferences => Low,
            AppDataKind::ApplicationSupport
            | AppDataKind::Containers
            | AppDataKind::LaunchAgents
            | AppDataKind::ApplicationScripts
            | AppDataKind::LocalAppData
            | AppDataKind::RoamingAppData => Medium,
        }
    }
}

/// A candidate location of application data. Only existing paths are returned.
#[derive(Debug, Clone)]
pub struct RelatedPath {
    pub kind: AppDataKind,
    pub path: PathBuf,
}

/// Who a startup item belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupScope {
    /// Runs for this user only, and can be changed without administrator rights.
    User,
    /// Installed for every user. Changing it needs administrator rights, so Prune shows it
    /// read-only rather than asking for a password.
    System,
}

/// When an item actually runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupTrigger {
    /// Starts at login / boot.
    AtLogin,
    /// Restarted whenever it exits.
    KeepAlive,
    /// Runs on a timer.
    Scheduled,
    /// Only starts when something asks for it (sockets, file watches, XPC).
    OnDemand,
}

/// Whether a permission has been granted to the running process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionState {
    Granted,
    Denied,
    /// The OS has no such permission, so nothing is missing.
    NotApplicable,
}

/// What the running process is and is not allowed to read.
///
/// Without this, a scan silently under-reports: macOS refuses `~/.Trash`, Safari's data and a
/// few other locations to processes without Full Disk Access, and the user sees a smaller
/// number with no explanation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    pub full_disk_access: PermissionState,
    /// Human-readable names of locations that were refused, for the UI to list.
    pub blocked: Vec<String>,
    /// Short instruction for granting it, or `None` when nothing is missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how_to_grant: Option<String>,
}

impl Permissions {
    pub fn not_applicable() -> Self {
        Self {
            full_disk_access: PermissionState::NotApplicable,
            blocked: Vec::new(),
            how_to_grant: None,
        }
    }
}

/// A program that starts by itself (Phase 7 – Startup Manager).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItem {
    /// Stable id derived from the source and the item's location.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// launchd label (macOS) or registry value name (Windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The plist, shortcut or registry key that defines the item.
    pub path: String,
    /// The program that gets executed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub enabled: bool,
    /// `launch_agent`, `launch_daemon`, `registry_run`, `startup_folder`.
    pub source: String,
    pub scope: StartupScope,
    pub trigger: StartupTrigger,
    /// Whether Prune can change this item without administrator rights.
    pub can_toggle: bool,
    /// Why it cannot be toggled, when `can_toggle` is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Which candidate paths running programs are using, as far as the OS can say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InUse {
    /// The candidates that are open, or hold something open, each with the name of a program
    /// using it when the OS reports one. A candidate that is not listed is not in use.
    Known(HashMap<PathBuf, Option<String>>),
    /// The question could not be answered: the reason, in words fit to show. Callers must say
    /// so rather than quietly treat every candidate as unused.
    Unknown(String),
}

impl InUse {
    /// Nothing is in use.
    pub fn none() -> Self {
        InUse::Known(HashMap::new())
    }
}

/// The contract every supported OS implements.
pub trait PlatformService: Send + Sync {
    fn platform(&self) -> Platform;
    fn known_paths(&self) -> KnownPaths;
    fn protected_paths(&self, known: &KnownPaths) -> ProtectedPaths;
    /// Installed applications without sizes (fast). Default: not implemented.
    fn applications(&self, known: &KnownPaths) -> Result<Vec<ApplicationInfo>> {
        let _ = known;
        Err(crate::PruneError::NotImplemented("applications"))
    }
    /// Existing locations where `app` keeps data outside its bundle / install dir.
    fn app_related_paths(&self, app: &ApplicationInfo, known: &KnownPaths) -> Vec<RelatedPath> {
        let _ = (app, known);
        Vec::new()
    }
    /// What the process may read. Cheap: a few `read_dir` probes.
    fn permissions(&self, known: &KnownPaths) -> Permissions {
        let _ = known;
        Permissions::not_applicable()
    }
    /// Opens the OS settings pane where the missing permission is granted.
    fn open_privacy_settings(&self) -> Result<()> {
        Err(crate::PruneError::NotImplemented("open_privacy_settings"))
    }
    /// Which of `candidates` a running program of this user is using: the path itself, or for
    /// a directory anything inside it (an open file, a socket, a working directory). Read-only.
    /// Default: unknown, so a platform that cannot tell never claims that nothing is in use.
    fn in_use(&self, candidates: &[PathBuf]) -> InUse {
        let _ = candidates;
        InUse::Unknown("this system cannot tell which files running programs have open".into())
    }
    /// A `git` that can be run without side effects, for asking a repository which files it
    /// tracks. Default: the first `git` on `PATH`. `None` when there is none, in which case
    /// build folders inside repositories are kept rather than guessed about.
    fn git(&self) -> Option<PathBuf> {
        find_on_path("git")
    }
    /// The battery, read-only. Default: none, which the Monitor shows as "no battery".
    fn battery(&self) -> Option<crate::models::BatteryStatus> {
        None
    }
    /// Connected wireless accessories that report their charge, read-only. Default: none.
    fn accessory_batteries(&self) -> Vec<crate::models::AccessoryBattery> {
        Vec::new()
    }
    /// Graphics processors and how busy they are, read-only. Default: none known.
    fn gpus(&self) -> Vec<crate::models::GpuStatus> {
        Vec::new()
    }
    /// Programs that start by themselves. Default: not implemented.
    fn startup_items(&self, known: &KnownPaths) -> Result<Vec<StartupItem>> {
        let _ = known;
        Err(crate::PruneError::NotImplemented("startup_items"))
    }
    /// Enable or disable a startup item. Never deletes anything; the change is reversible.
    fn set_startup_enabled(&self, item: &StartupItem, enabled: bool) -> Result<()> {
        let _ = (item, enabled);
        Err(crate::PruneError::NotImplemented("set_startup_enabled"))
    }
}

/// The first executable called `name` (plus `.exe` on Windows) in a directory on `PATH`.
pub(crate) fn find_on_path(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&file))
        .find(|path| path.is_file())
}

/// Folders another program keeps an index of, the same on every platform. Removing a file in
/// one behind its back leaves the index pointing at data that is gone, so nothing inside may be
/// removed by Prune; the program's own command removes things properly. Removing the whole
/// folder (uninstalling the program) is still possible.
///
/// - `~/.ollama/models`: Ollama's manifests and the content-addressed files they name. Use
///   `ollama rm`. Without this, the Storage view offered its multi-gigabyte files as large
///   files to remove.
pub(crate) fn managed_stores(home: &Path) -> Vec<PathBuf> {
    vec![home.join(".ollama").join("models")]
}

/// Where applications keep their own data in the home folder: `~/Library` on macOS,
/// `AppData` on Windows. Elsewhere such data lives in hidden folders, which callers that care
/// already treat as an application's.
pub(crate) fn app_data_roots(home: &Path) -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        macos::app_data_roots(home)
    }
    #[cfg(target_os = "windows")]
    {
        windows::app_data_roots(home)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = home;
        Vec::new()
    }
}

/// The bytes only this file holds, which is what removing it frees, when the filesystem says.
///
/// On APFS a cloned copy shares its blocks with the original and holds nothing of its own.
/// `None` means unknown, and callers fall back to the allocated size.
pub(crate) fn private_bytes(path: &Path) -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        macos::clones::private_bytes(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

/// The platform service for the OS this binary was compiled for.
pub fn current() -> Box<dyn PlatformService> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacosPlatform)
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsPlatform)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Box::new(generic::GenericPlatform)
    }
}

/// Candidate project directories shared by all platforms; only existing ones are returned,
/// and each folder once however many candidate spellings reach it.
pub(crate) fn existing_project_roots(home: &std::path::Path) -> Vec<PathBuf> {
    const CANDIDATES: &[&str] = &[
        "Projects",
        "projects",
        "Developer",
        "dev",
        "Dev",
        "workspace",
        "Workspace",
        "src",
        "code",
        "Code",
        "repos",
        "git",
        "GitHub",
        "Documents/GitHub",
        "Documents/Projects",
        "Documents/projects",
        "Documents/workspace",
        "Documents/dev",
        "Documents/code",
        "Desktop",
    ];
    let mut roots: Vec<PathBuf> = Vec::new();
    for path in CANDIDATES.iter().map(|c| home.join(c)) {
        // On a case-insensitive volume (the macOS and Windows default) `Projects` and
        // `projects` are one folder. Scanning it twice listed every artifact twice, doubled
        // the total, and left a plan whose second copy of each item failed as missing.
        if path.is_dir()
            && !roots
                .iter()
                .any(|kept| same_file::is_same_file(kept, &path).unwrap_or(false))
        {
            roots.push(path);
        }
    }
    roots
}

/// Helper shared by platform implementations.
pub(crate) fn existing(path: PathBuf) -> Option<PathBuf> {
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

/// Maps open paths reported by the OS onto the candidates they fall inside.
///
/// A path can be reported in a different spelling from the one a candidate was found under:
/// macOS reports `/private/var/folders/…` for files opened through `/var/folders/…`, but a
/// Unix socket under the name it was bound with. Each candidate is therefore matched as given
/// and with its parent resolved (the name kept, so a link is matched by where it sits, not by
/// what it points at). Resolving one parent per directory, rather than every candidate, keeps
/// this cheap for a temporary folder with tens of thousands of entries.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn match_open_paths(
    candidates: &[PathBuf],
    open: impl IntoIterator<Item = (PathBuf, Option<String>)>,
) -> HashMap<PathBuf, Option<String>> {
    let mut resolved_parents: HashMap<&Path, Option<PathBuf>> = HashMap::new();
    let mut spellings: HashMap<PathBuf, &PathBuf> = HashMap::new();
    for candidate in candidates {
        spellings.insert(candidate.clone(), candidate);
        let (Some(parent), Some(name)) = (candidate.parent(), candidate.file_name()) else {
            continue;
        };
        let real_parent = resolved_parents
            .entry(parent)
            .or_insert_with(|| parent.canonicalize().ok());
        if let Some(real_parent) = real_parent {
            spellings.insert(real_parent.join(name), candidate);
        }
    }
    // Only paths under one of the candidates' directories can fall inside a candidate; checking
    // that first avoids walking the ancestors of every file open anywhere on the machine.
    let mut parents: Vec<PathBuf> = resolved_parents
        .iter()
        .flat_map(|(given, real)| std::iter::once(given.to_path_buf()).chain(real.clone()))
        .collect();
    parents.sort();
    parents.dedup();

    let mut found: HashMap<PathBuf, Option<String>> = HashMap::new();
    for (path, program) in open {
        if !parents.iter().any(|p| path.starts_with(p)) {
            continue;
        }
        let hit = path.ancestors().find_map(|a| spellings.get(a).copied());
        if let Some(candidate) = hit {
            let slot = found.entry(candidate.clone()).or_insert(None);
            if slot.is_none() {
                *slot = program;
            }
        }
    }
    found
}

#[cfg(test)]
mod in_use_tests {
    use super::*;

    #[test]
    fn an_open_file_marks_the_candidate_it_is_inside() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("T");
        std::fs::create_dir_all(root.join("busy/deep")).unwrap();
        std::fs::create_dir_all(root.join("idle")).unwrap();
        std::fs::write(root.join("lone.lock"), b"x").unwrap();
        let candidates = vec![root.join("busy"), root.join("idle"), root.join("lone.lock")];

        let real = root.canonicalize().unwrap();
        let open = vec![
            // Reported resolved, the way macOS reports an open file.
            (real.join("busy/deep/file"), Some("Editor".to_string())),
            // Reported as given, the way macOS reports a socket.
            (root.join("lone.lock"), None),
            // Elsewhere entirely.
            (dir.path().join("elsewhere/idle"), Some("Other".to_string())),
            // The directory itself, not inside a candidate.
            (real.clone(), Some("Shell".to_string())),
        ];
        let found = match_open_paths(&candidates, open);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[&root.join("busy")].as_deref(), Some("Editor"));
        assert_eq!(found[&root.join("lone.lock")], None);
    }

    #[test]
    fn a_name_that_only_starts_like_a_candidate_is_not_inside_it() {
        let dir = tempfile::tempdir().unwrap();
        let candidates = vec![dir.path().join("cache")];
        let open = vec![(dir.path().join("cache-2/file"), None)];
        assert!(match_open_paths(&candidates, open).is_empty());
    }
}

#[cfg(test)]
mod project_root_tests {
    use super::*;

    #[test]
    fn one_folder_reached_by_two_spellings_is_one_root() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("Projects")).unwrap();
        std::fs::create_dir(home.path().join("code")).unwrap();
        let roots = existing_project_roots(home.path());
        // On a case-insensitive volume `projects` also exists, as the same folder.
        assert_eq!(roots.len(), 2, "{roots:?}");
        assert!(roots[0].ends_with("Projects"));
        assert!(roots[1].ends_with("code"));
    }

    #[test]
    fn distinct_folders_stay_distinct() {
        let home = tempfile::tempdir().unwrap();
        for name in ["Projects", "workspace", "Documents/workspace"] {
            std::fs::create_dir_all(home.path().join(name)).unwrap();
        }
        assert_eq!(existing_project_roots(home.path()).len(), 3);
    }
}
