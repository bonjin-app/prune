//! Duplicate files: identical copies of the same content under one folder.
//!
//! Found in three passes, each over fewer files than the last:
//!
//! 1. **Length.** One walk; only files of at least `min_bytes` that share their exact length
//!    with another file go on. Hard links to one file are one copy, not two.
//! 2. **Sample.** The first and last 64 KiB of each, hashed. Most same-length files differ
//!    here, and reading 128 KiB is cheap next to reading gigabytes.
//! 3. **Content.** The whole file, hashed with a 128-bit SipHash keyed afresh for every run, so
//!    no file can be prepared in advance to collide with another.
//!
//! What removing a copy frees is measured, not assumed: on APFS a cloned copy shares its blocks
//! with the original, and removing it frees nothing (see [`crate::platform::private_bytes`]).
//!
//! **Not every copy may go.** A file inside an application bundle, a Git repository, installed
//! dependencies or an application's own data folder is identical to another only by accident
//! of how it was built; removing it breaks the thing it belongs to. Such copies are listed, and
//! can be the copy that stays, but are never offered. In every group at least one copy stays.
//!
//! Read-only. Removal goes through the cleanup pipeline like large files: [`DuplicateReport::
//! scan_result`] turns the groups into targets, each carrying the copy that stays as
//! [`DuplicateOf`], which the engine checks again before anything is removed.

use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use chrono::{DateTime, Utc};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::{skip_when_root, DiskScanStatus};
use crate::models::{
    Category, CleanupTarget, DuplicateOf, RiskLevel, ScanIssue, ScanResult, TargetGroup, TargetKind,
};
use crate::safety::git_tracked::{self, GitEvidence};
use crate::safety::SafetyPolicy;
use crate::sync::LockExt;

/// Provider id for duplicate copies in the cleanup pipeline.
pub const DUPLICATES_PROVIDER: &str = "duplicate_files";

/// Files smaller than this are not worth the reading: a thousand duplicate icons free less
/// than one duplicate video.
pub const DEFAULT_MIN_BYTES: u64 = 1_000_000;

const SAMPLE: u64 = 64 * 1024;
const CHUNK: usize = 1024 * 1024;
const PROGRESS_EVERY: u64 = 2048;
const MAX_ISSUES: usize = 200;
const MAX_GROUPS: usize = 5000;

/// Folders whose files belong to a whole that one missing file breaks.
const DEPENDENCY_DIRS: &[&str] = &[
    "node_modules",
    "site-packages",
    "dist-packages",
    "Pods",
    "Carthage",
    "DerivedData",
    "bower_components",
    "jspm_packages",
    "__pycache__",
];

/// Folders a build writes and rewrites as a whole. A single file taken out of one leaves the
/// build's own bookkeeping wrong; the Developer view cleans the whole folder instead.
const BUILD_OUTPUT_DIRS: &[&str] = &[
    "intermediates",
    "Intermediates.noindex",
    "CompilationCache.noindex",
    "Build",
    "build",
    "target",
    ".build",
    "obj",
];

/// The parts of a Unity project's `Library` folder that are its import and build caches.
const UNITY_LIBRARY_CACHES: &[&str] = &[
    "Bee",
    "PlayerDataCache",
    "AtlasCache",
    "Artifacts",
    "ShaderCache",
    "ScriptAssemblies",
    "PackageCache",
    "BuildPlayerData",
];

/// Folder extensions macOS treats as a single item (bundles and packages).
const PACKAGE_EXTENSIONS: &[&str] = &[
    "app",
    "appex",
    "bundle",
    "framework",
    "kext",
    "plugin",
    "xpc",
    "xcarchive",
    "xcframework",
    "dsym",
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "fcpbundle",
    "logicx",
    "band",
    "pages",
    "numbers",
    "key",
    "sparsebundle",
    "lrlibrary",
    "imovielibrary",
    "rtfd",
];

/// One copy in a group of identical files.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateCopy {
    /// Id usable with `cleaner_preview` (targets live in the duplicates session).
    pub target_id: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_at: Option<DateTime<Utc>>,
    /// What removing this copy would free. Zero for a clone that shares all its blocks.
    pub reclaimable_bytes: u64,
    /// The copy chosen to stay. Exactly one per group, unless other copies stay anyway.
    pub keep: bool,
    /// Why this copy can never be offered, when it cannot. Such a copy stays, like the kept one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stays_because: Option<String>,
}

impl DuplicateCopy {
    /// Whether this copy is offered for removal.
    pub fn removable(&self) -> bool {
        !self.keep && self.stays_because.is_none()
    }
}

/// Identical files: same length, same content.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    /// Stable within one report.
    pub key: String,
    /// Length of each copy.
    pub size_bytes: u64,
    pub copies: Vec<DuplicateCopy>,
    /// What removing every offered copy would free.
    pub reclaimable_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateStage {
    /// Walking the folder and grouping files by length.
    Listing,
    /// Reading files to compare their content.
    Comparing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateProgress {
    pub scan_id: String,
    pub stage: DuplicateStage,
    pub files: u64,
    /// Bytes read so far while comparing.
    pub bytes_read: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateReport {
    pub scan_id: String,
    pub root: String,
    pub status: DiskScanStatus,
    pub started_at: DateTime<Utc>,
    pub duration_ms: u64,
    pub min_bytes: u64,
    /// Files walked, of any size.
    pub files_examined: u64,
    /// Bytes read to compare content.
    pub bytes_read: u64,
    /// Largest saving first.
    pub groups: Vec<DuplicateGroup>,
    pub reclaimable_bytes: u64,
    /// More groups were found than are listed.
    pub truncated: bool,
    pub issues: Vec<ScanIssue>,
}

/// A file found during the walk.
#[derive(Debug, Clone)]
struct Found {
    path: PathBuf,
    len: u64,
    allocated: u64,
    /// Another name for the same file exists, so removing this name frees nothing.
    linked: bool,
    modified: Option<DateTime<Utc>>,
}

/// Why a file has no hash: it could not be read (worth reporting), or the search stopped or
/// the file changed under it (not).
enum Unhashed {
    Unreadable(String),
    Quiet,
}

impl From<std::io::Error> for Unhashed {
    fn from(e: std::io::Error) -> Self {
        Unhashed::Unreadable(e.to_string())
    }
}

/// Collects issues up to a bound, counting the rest.
#[derive(Default)]
struct Issues(Vec<ScanIssue>);

impl Issues {
    fn push(&mut self, path: &Path, message: impl Into<String>) {
        if self.0.len() < MAX_ISSUES {
            self.0.push(ScanIssue {
                path: path.to_string_lossy().into_owned(),
                message: message.into(),
            });
        }
    }
}

/// Finds identical files of at least `min_bytes` under `root`. Blocking; honours `cancel`.
///
/// `home` decides which copies belong to applications: those under the platform's application
/// data folders or in hidden folders of the home directory. `git` is asked about copies inside
/// a repository; without it, those copies are never offered.
#[allow(clippy::too_many_arguments)]
pub fn find(
    scan_id: &str,
    root: &Path,
    home: &Path,
    git: Option<&Path>,
    policy: &SafetyPolicy,
    min_bytes: u64,
    cancel: &AtomicBool,
    on_progress: &(dyn Fn(DuplicateProgress) + Send + Sync),
) -> DuplicateReport {
    let started = Instant::now();
    let started_at = Utc::now();
    let min_bytes = min_bytes.max(1);
    let mut issues = Issues::default();
    // Every path compared below must be spelled the same way. Callers canonicalize the root,
    // which on Windows adds the `\\?\` prefix and on macOS resolves `/var` to `/private/var`;
    // a home folder or application-data root left as given would then never contain anything,
    // and files an application owns would be offered as ordinary copies.
    let root = &spelled(root);
    let home = &spelled(home);

    let (by_len, files_examined, mut cancelled) =
        list(scan_id, root, min_bytes, cancel, on_progress, &mut issues);

    let bytes_read = AtomicU64::new(0);
    let mut groups: Vec<Vec<Found>> = Vec::new();
    if !cancelled {
        let comparing = |bytes_read: u64| {
            on_progress(DuplicateProgress {
                scan_id: scan_id.to_string(),
                stage: DuplicateStage::Comparing,
                files: files_examined,
                bytes_read,
                current_path: None,
            })
        };
        comparing(0);
        let unreadable = Mutex::new(Vec::new());
        let candidates: Vec<Vec<Found>> = by_len.into_values().filter(|v| v.len() > 1).collect();
        let sampled = split_by(
            candidates,
            |f| sample_hash(f, &bytes_read),
            cancel,
            &unreadable,
        );
        let compared = split_by(
            sampled,
            |f| content_hash(f, &bytes_read, cancel),
            cancel,
            &unreadable,
        );
        cancelled = cancel.load(Ordering::Relaxed);
        groups = compared;
        for (path, reason) in unreadable.into_inner().unwrap_or_else(|e| e.into_inner()) {
            issues.push(&path, reason);
        }
        comparing(bytes_read.load(Ordering::Relaxed));
    }

    let app_roots: Vec<PathBuf> = crate::platform::app_data_roots(home)
        .iter()
        .map(|r| spelled(r))
        .collect();
    let mut built: Vec<DuplicateGroup> = if cancelled {
        Vec::new()
    } else {
        groups
            .into_par_iter()
            .filter_map(|copies| build_group(copies, home, &app_roots, git, policy))
            .collect()
    };
    built.sort_by(|a, b| {
        b.reclaimable_bytes
            .cmp(&a.reclaimable_bytes)
            .then_with(|| a.copies[0].path.cmp(&b.copies[0].path))
    });
    let truncated = built.len() > MAX_GROUPS;
    built.truncate(MAX_GROUPS);
    let reclaimable_bytes = built.iter().map(|g| g.reclaimable_bytes).sum();

    DuplicateReport {
        scan_id: scan_id.to_string(),
        root: root.to_string_lossy().into_owned(),
        status: if cancelled {
            DiskScanStatus::Cancelled
        } else {
            DiskScanStatus::Completed
        },
        started_at,
        duration_ms: started.elapsed().as_millis() as u64,
        min_bytes,
        files_examined,
        bytes_read: bytes_read.load(Ordering::Relaxed),
        groups: built,
        reclaimable_bytes,
        truncated,
        issues: issues.0,
    }
}

/// `path` canonicalized when it exists, as given otherwise.
fn spelled(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Pass 1: every regular file of at least `min_bytes`, by exact length, one entry per
/// physical file.
fn list(
    scan_id: &str,
    root: &Path,
    min_bytes: u64,
    cancel: &AtomicBool,
    on_progress: &(dyn Fn(DuplicateProgress) + Send + Sync),
    issues: &mut Issues,
) -> (HashMap<u64, Vec<Found>>, u64, bool) {
    let mut by_len: HashMap<u64, Vec<Found>> = HashMap::new();
    #[cfg(unix)]
    let mut seen: std::collections::HashSet<(u64, u64)> = std::collections::HashSet::new();
    let mut files: u64 = 0;
    let mut walker = WalkDir::new(root).follow_links(false).into_iter();
    while let Some(entry) = walker.next() {
        if files % 64 == 0 && cancel.load(Ordering::Relaxed) {
            return (by_len, files, true);
        }
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                let path = e.path().map(Path::to_path_buf).unwrap_or_default();
                issues.push(&path, e.to_string());
                continue;
            }
        };
        let path = entry.path();
        if entry.depth() > 0 && skip_when_root(root, path) {
            walker.skip_current_dir();
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        files += 1;
        if files % PROGRESS_EVERY == 0 {
            on_progress(DuplicateProgress {
                scan_id: scan_id.to_string(),
                stage: DuplicateStage::Listing,
                files,
                bytes_read: 0,
                current_path: Some(path.to_string_lossy().into_owned()),
            });
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(e) => {
                issues.push(path, e.to_string());
                continue;
            }
        };
        if meta.len() < min_bytes {
            continue;
        }
        // Copies are named by their path as text. A name that is not valid Unicode would be
        // stored altered, and could then name a different file than the one compared.
        if path.to_str().is_none() {
            issues.push(
                path,
                "its name is not valid Unicode, so it was not compared",
            );
            continue;
        }
        #[cfg(unix)]
        let linked = {
            use std::os::unix::fs::MetadataExt;
            // A second name for a file already listed: removing it frees nothing.
            if meta.nlink() > 1 && !seen.insert((meta.dev(), meta.ino())) {
                continue;
            }
            meta.nlink() > 1
        };
        #[cfg(not(unix))]
        let linked = false;
        by_len.entry(meta.len()).or_default().push(Found {
            path: path.to_path_buf(),
            len: meta.len(),
            allocated: crate::fs::file_bytes(&meta),
            linked,
            modified: meta.modified().ok().map(DateTime::<Utc>::from),
        });
    }
    (by_len, files, false)
}

/// Splits each group by `key`, in parallel, keeping only sub-groups of two or more. A file
/// whose key cannot be read drops out; if it could not be read, it is listed in `unreadable`.
fn split_by<K, F>(
    groups: Vec<Vec<Found>>,
    key: F,
    cancel: &AtomicBool,
    unreadable: &Mutex<Vec<(PathBuf, String)>>,
) -> Vec<Vec<Found>>
where
    K: std::hash::Hash + Eq + Send,
    F: Fn(&Found) -> Result<K, Unhashed> + Sync,
{
    groups
        .into_par_iter()
        .flat_map_iter(|group| {
            if cancel.load(Ordering::Relaxed) {
                return Vec::new();
            }
            let keyed: Vec<(K, Found)> = group
                .into_par_iter()
                .filter_map(|f| match key(&f) {
                    Ok(k) => Some((k, f)),
                    Err(Unhashed::Unreadable(reason)) => {
                        unreadable.lock_recover().push((f.path, reason));
                        None
                    }
                    Err(Unhashed::Quiet) => None,
                })
                .collect();
            let mut by_key: HashMap<K, Vec<Found>> = HashMap::new();
            for (k, f) in keyed {
                by_key.entry(k).or_default().push(f);
            }
            by_key
                .into_values()
                .filter(|v| v.len() > 1)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Pass 2: the first and last [`SAMPLE`] bytes. Same keys in every run, so it can be plain.
fn sample_hash(file: &Found, bytes_read: &AtomicU64) -> Result<(u64, u64), Unhashed> {
    let mut f = std::fs::File::open(&file.path)?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut buffer = vec![0u8; SAMPLE as usize];
    let head = read_up_to(&mut f, &mut buffer)?;
    hasher.write(&buffer[..head]);
    let mut read = head as u64;
    if file.len > SAMPLE * 2 {
        f.seek(SeekFrom::End(-(SAMPLE as i64)))?;
        let tail = read_up_to(&mut f, &mut buffer)?;
        hasher.write(&buffer[..tail]);
        read += tail as u64;
    } else if file.len > SAMPLE {
        let rest = read_up_to(&mut f, &mut buffer)?;
        hasher.write(&buffer[..rest]);
        read += rest as u64;
    }
    bytes_read.fetch_add(read, Ordering::Relaxed);
    Ok((file.len, hasher.finish()))
}

/// Two independently keyed SipHash instances. `RandomState` keys are random per process, so a
/// 128-bit result cannot be aimed at; they are fixed for the process so all threads agree.
static RUN_KEYS: std::sync::OnceLock<(RandomState, RandomState)> = std::sync::OnceLock::new();

/// Pass 3: the whole file, 128 bits.
fn content_hash(
    file: &Found,
    bytes_read: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<(u64, u128), Unhashed> {
    let keys = RUN_KEYS.get_or_init(|| (RandomState::new(), RandomState::new()));
    let mut a = keys.0.build_hasher();
    let mut b = keys.1.build_hasher();
    let mut f = std::fs::File::open(&file.path)?;
    let mut buffer = vec![0u8; CHUNK];
    let mut total: u64 = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Unhashed::Quiet);
        }
        let n = match f.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        a.write(&buffer[..n]);
        b.write(&buffer[..n]);
        total += n as u64;
        bytes_read.fetch_add(n as u64, Ordering::Relaxed);
    }
    // A file that grew or shrank while it was read is not the file that was listed.
    if total != file.len {
        return Err(Unhashed::Quiet);
    }
    Ok((
        file.len,
        (u128::from(a.finish()) << 64) | u128::from(b.finish()),
    ))
}

fn read_up_to(f: &mut std::fs::File, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match f.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

/// Why a copy at `path` must never be offered, if it must not.
pub(crate) fn stays_because(
    path: &Path,
    home: &Path,
    app_roots: &[PathBuf],
    policy: &SafetyPolicy,
) -> Option<&'static str> {
    if app_roots.iter().any(|r| path.starts_with(r)) {
        return Some("belongs to an application's own data");
    }
    let parent = path.parent().unwrap_or(path);
    let inside = parent.strip_prefix(home).unwrap_or(parent);
    let mut previous: Option<String> = None;
    for part in inside.components() {
        let Component::Normal(name) = part else {
            continue;
        };
        let name = name.to_string_lossy().into_owned();
        if name == ".git" {
            return Some("part of a Git repository");
        }
        // Under the home folder a hidden folder is an application's or a tool's. Elsewhere
        // (a chosen external drive) only the ones above are known to be.
        if name.starts_with('.') && parent.starts_with(home) {
            return Some("inside a hidden folder an application or tool manages");
        }
        if DEPENDENCY_DIRS.contains(&name.as_str()) {
            return Some("part of installed dependencies");
        }
        if BUILD_OUTPUT_DIRS.contains(&name.as_str()) {
            return Some("part of a build output; clean the whole folder from Developer");
        }
        if name == "caches" && previous.as_deref() == Some("gradle") {
            return Some("part of a Gradle cache; clean it from Developer");
        }
        if previous.as_deref() == Some("Library") && UNITY_LIBRARY_CACHES.contains(&name.as_str()) {
            return Some("part of a Unity project's cache; clean it from Developer");
        }
        if let Some((_, ext)) = name.rsplit_once('.') {
            if PACKAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
                return Some("inside an app or package; removing one file would break it");
            }
        }
        previous = Some(name);
    }
    if parent.ancestors().any(|a| a.join("pyvenv.cfg").is_file()) {
        return Some("part of a Python environment");
    }
    if policy.is_protected(path) {
        return Some("Prune never removes files here");
    }
    None
}

/// Why a copy inside a Git repository must stay: the repository tracks it, or Git could not
/// say. Removing a tracked file shows up as a deletion in the repository.
fn tracked_by_git(path: &Path, git: Option<&Path>) -> Option<String> {
    git_tracked::repository_of(path.parent()?)?;
    match git_tracked::inspect(git, path, &AtomicBool::new(false)) {
        GitEvidence::NotInRepository | GitEvidence::Untracked => None,
        GitEvidence::Tracked | GitEvidence::Repository => {
            Some("tracked by Git; removing it would show as a deletion".into())
        }
        GitEvidence::Unknown(reason) => Some(format!("inside a Git repository ({reason})")),
    }
}

/// Turns identical files into a group with one copy chosen to stay, or `None` when nothing in
/// it can be offered.
fn build_group(
    mut found: Vec<Found>,
    home: &Path,
    app_roots: &[PathBuf],
    git: Option<&Path>,
    policy: &SafetyPolicy,
) -> Option<DuplicateGroup> {
    found.sort_by(|a, b| a.path.cmp(&b.path));
    let size_bytes = found[0].len;
    let mut copies: Vec<DuplicateCopy> = found
        .iter()
        .map(|f| DuplicateCopy {
            target_id: CleanupTarget::make_id(DUPLICATES_PROVIDER, &f.path),
            path: f.path.to_string_lossy().into_owned(),
            modified_at: f.modified,
            reclaimable_bytes: if f.linked {
                0
            } else {
                crate::platform::private_bytes(&f.path).unwrap_or(f.allocated)
            },
            keep: false,
            stays_because: stays_because(&f.path, home, app_roots, policy)
                .map(str::to_string)
                .or_else(|| tracked_by_git(&f.path, git)),
        })
        .collect();
    if copies.iter().all(|c| c.stays_because.is_some()) {
        return None;
    }
    // When something stays anyway, nothing more needs to; otherwise keep the oldest copy
    // (most likely the original), then the one nearest the top of the folder.
    if copies.iter().all(|c| c.stays_because.is_none()) {
        let keep = copies
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                a.modified_at
                    .cmp(&b.modified_at)
                    .then_with(|| depth(&a.path).cmp(&depth(&b.path)))
                    .then_with(|| a.path.cmp(&b.path))
            })
            .map(|(i, _)| i)?;
        copies[keep].keep = true;
    }
    let mut group = DuplicateGroup {
        key: copies[0].target_id.clone(),
        size_bytes,
        copies,
        reclaimable_bytes: 0,
    };
    group.recompute();
    (group.reclaimable_bytes > 0).then_some(group)
}

fn depth(path: &str) -> usize {
    Path::new(path).components().count()
}

impl DuplicateGroup {
    fn recompute(&mut self) {
        self.reclaimable_bytes = self
            .copies
            .iter()
            .filter(|c| c.removable())
            .map(|c| c.reclaimable_bytes)
            .sum();
    }

    /// The copy the others are compared with before removal: the kept one, or the first that
    /// stays for another reason.
    fn anchor(&self) -> Option<&DuplicateCopy> {
        self.copies
            .iter()
            .find(|c| c.keep)
            .or_else(|| self.copies.iter().find(|c| c.stays_because.is_some()))
    }
}

impl DuplicateReport {
    /// Makes `target_id` the copy that stays in its group; the copy that stayed before is
    /// offered instead. Returns `false` when the id is unknown or the copy stays already.
    pub fn keep(&mut self, target_id: &str) -> bool {
        let Some(group) = self
            .groups
            .iter_mut()
            .find(|g| g.copies.iter().any(|c| c.target_id == target_id))
        else {
            return false;
        };
        let Some(chosen) = group.copies.iter().position(|c| c.target_id == target_id) else {
            return false;
        };
        if !group.copies[chosen].removable() {
            return false;
        }
        for copy in &mut group.copies {
            copy.keep = false;
        }
        group.copies[chosen].keep = true;
        group.recompute();
        self.reclaimable_bytes = self.groups.iter().map(|g| g.reclaimable_bytes).sum();
        true
    }

    /// Drops copies that were removed, and groups left with nothing to offer. A group whose
    /// copy that stays was removed (by a preview made before **Keep this** moved it) is dropped
    /// whole: every offer in it names a file that is gone, and a new search sorts it out.
    pub fn forget_removed(&mut self, target_ids: &[String]) {
        self.groups.retain(|g| {
            !g.copies
                .iter()
                .any(|c| c.keep && target_ids.contains(&c.target_id))
        });
        for group in &mut self.groups {
            group.copies.retain(|c| !target_ids.contains(&c.target_id));
            group.recompute();
        }
        self.groups
            .retain(|g| g.copies.len() > 1 && g.reclaimable_bytes > 0);
        self.reclaimable_bytes = self.groups.iter().map(|g| g.reclaimable_bytes).sum();
    }

    /// Every copy as a cleanup target: offered copies at `Medium`, each tied to the copy that
    /// stays; the rest `Protected`, so the preview refuses them.
    pub fn scan_result(&self) -> ScanResult {
        let mut targets = Vec::new();
        for group in &self.groups {
            let Some(anchor) = group.anchor() else {
                continue;
            };
            let name = Path::new(&anchor.path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let tag = TargetGroup {
                key: group.key.clone(),
                label: name,
                last_active_at: None,
            };
            for copy in &group.copies {
                let path = PathBuf::from(&copy.path);
                let (risk, description, duplicate_of) = if copy.removable() {
                    (
                        RiskLevel::Medium,
                        format!("Same content as {}", anchor.path),
                        Some(DuplicateOf {
                            path: anchor.path.clone(),
                            len: group.size_bytes,
                            modified_at: anchor.modified_at,
                            own_len: group.size_bytes,
                            own_modified_at: copy.modified_at,
                        }),
                    )
                } else if copy.keep {
                    (
                        RiskLevel::Protected,
                        "The copy that stays".to_string(),
                        None,
                    )
                } else {
                    (
                        RiskLevel::Protected,
                        format!(
                            "Stays: {}",
                            copy.stays_because.as_deref().unwrap_or_default()
                        ),
                        None,
                    )
                };
                targets.push(CleanupTarget {
                    id: copy.target_id.clone(),
                    provider_id: DUPLICATES_PROVIDER.into(),
                    label: path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    path: copy.path.clone(),
                    kind: TargetKind::File,
                    size_bytes: copy.reclaimable_bytes,
                    file_count: 1,
                    risk,
                    description: Some(description),
                    modified_at: copy.modified_at,
                    permanent_only: false,
                    group: Some(tag.clone()),
                    duplicate_of,
                });
            }
        }
        let mut result = ScanResult {
            provider_id: DUPLICATES_PROVIDER.into(),
            provider_name: "Duplicate Files".into(),
            category: Category::DuplicateFiles,
            targets,
            total_bytes: 0,
            total_files: 0,
            protected_bytes: 0,
            duration_ms: self.duration_ms,
            issues: Vec::new(),
        };
        result.recompute_totals();
        result
    }
}

/// Why removing the copy at `own` would no longer leave an identical copy behind, if it would
/// not. Called by the engine at preview and immediately before removal.
pub fn objection(own: &Path, of: &DuplicateOf) -> Option<String> {
    let kept = Path::new(&of.path);
    match std::fs::symlink_metadata(kept) {
        Err(_) => return Some("the copy that stays is gone".into()),
        Ok(m) if !m.is_file() => return Some("the copy that stays is no longer a file".into()),
        Ok(m) if !unchanged(&m, of.len, of.modified_at) => {
            return Some("the copy that stays has changed since the scan".into())
        }
        Ok(_) => {}
    }
    match std::fs::symlink_metadata(own) {
        // A missing target is the removal's business, reported there as usual.
        Err(_) => return None,
        Ok(m) if !m.is_file() || !unchanged(&m, of.own_len, of.own_modified_at) => {
            return Some("this copy has changed since the scan".into())
        }
        Ok(_) => {}
    }
    // Two names for one file (a hard link, or a path that reaches the other through a link):
    // removing this one would remove the content from both.
    if same_file::is_same_file(own, kept).unwrap_or(true) {
        return Some("it is the same file as the copy that stays".into());
    }
    None
}

fn unchanged(meta: &std::fs::Metadata, len: u64, modified: Option<DateTime<Utc>>) -> bool {
    meta.len() == len && meta.modified().ok().map(DateTime::<Utc>::from) == modified
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::ProtectedPaths;
    use std::fs;

    fn policy_for(root: &Path) -> SafetyPolicy {
        SafetyPolicy::from_protected(ProtectedPaths {
            allowed_roots: vec![root.to_path_buf()],
            ..Default::default()
        })
    }

    fn run(root: &Path, home: &Path) -> DuplicateReport {
        find(
            "t",
            root,
            home,
            None,
            &policy_for(root),
            1024,
            &AtomicBool::new(false),
            &|_| {},
        )
    }

    /// Bytes no clone shares: each file written out, never copied.
    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn content(seed: u8) -> Vec<u8> {
        (0..8192u32).map(|i| (i as u8).wrapping_mul(seed)).collect()
    }

    #[test]
    fn finds_identical_files_and_keeps_one_of_each() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("a/movie.mp4"), &content(3));
        write(&root.join("b/movie copy.mp4"), &content(3));
        write(&root.join("c/movie (1).mp4"), &content(3));
        // Same length, different content: not a duplicate.
        write(&root.join("d/other.mp4"), &content(5));
        // Too small to bother with.
        write(&root.join("e/tiny"), b"x");
        write(&root.join("e/tiny2"), b"x");

        let report = run(&root, &root);
        assert_eq!(report.status, DiskScanStatus::Completed);
        assert_eq!(report.groups.len(), 1);
        let group = &report.groups[0];
        assert_eq!(group.copies.len(), 3);
        assert_eq!(group.copies.iter().filter(|c| c.keep).count(), 1);
        assert_eq!(group.copies.iter().filter(|c| c.removable()).count(), 2);
        assert!(group.reclaimable_bytes > 0);
        assert_eq!(report.reclaimable_bytes, group.reclaimable_bytes);
    }

    #[test]
    fn a_difference_past_the_sample_is_still_a_difference() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut one = vec![1u8; (SAMPLE * 3) as usize];
        let two = one.clone();
        one[(SAMPLE + 10) as usize] = 2;
        write(&root.join("one"), &one);
        write(&root.join("two"), &two);
        assert!(run(&root, &root).groups.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn hard_links_are_one_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("one"), &content(7));
        fs::hard_link(root.join("one"), root.join("two")).unwrap();
        assert!(run(&root, &root).groups.is_empty());
    }

    /// A clone shares every block with its original: removing it frees nothing, so it is not
    /// offered as a saving.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_clone_is_not_a_saving() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("original"), &content(12));
        let cloned = std::process::Command::new("/bin/cp")
            .arg("-c")
            .arg(root.join("original"))
            .arg(root.join("clone"))
            .status()
            .is_ok_and(|s| s.success());
        if !cloned || crate::platform::private_bytes(&root.join("clone")) != Some(0) {
            return; // not APFS here
        }
        assert!(run(&root, &root).groups.is_empty());
    }

    #[test]
    fn copies_inside_apps_repositories_and_dependencies_stay() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let bytes = content(9);
        write(&home.join("Downloads/lib.so"), &bytes);
        write(&home.join("Tool.app/Contents/Frameworks/lib.so"), &bytes);
        write(&home.join("proj/.git/objects/pack/lib.so"), &bytes);
        write(&home.join("proj/node_modules/x/lib.so"), &bytes);
        write(&home.join(".cache/model/lib.so"), &bytes);
        write(&home.join("env1/lib/python3/lib.so"), &bytes);
        write(&home.join("env1/pyvenv.cfg"), b"home = /usr");
        write(&home.join("game/Library/Bee/artifacts/lib.so"), &bytes);
        write(
            &home.join("app/android/app/build/intermediates/lib.so"),
            &bytes,
        );
        write(&home.join("Review/gradle/caches/transforms/lib.so"), &bytes);

        let report = run(&home, &home);
        assert_eq!(report.groups.len(), 1);
        let group = &report.groups[0];
        let offered: Vec<&str> = group
            .copies
            .iter()
            .filter(|c| c.removable())
            .map(|c| c.path.as_str())
            .collect();
        assert_eq!(offered, [home.join("Downloads/lib.so").to_str().unwrap()]);
        // Something stays anyway, so no copy needed choosing.
        assert!(group.copies.iter().all(|c| !c.keep));
        for copy in group.copies.iter().filter(|c| !c.removable()) {
            assert!(copy.stays_because.is_some(), "{}", copy.path);
        }
    }

    /// A file a repository tracks stays, even when it is the newer copy; an untracked copy in
    /// the same repository can go.
    #[test]
    fn a_file_git_tracks_is_never_offered() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let bytes = content(17);
        write(&root.join("Downloads/old.bin"), &bytes);
        let repo = root.join("Projects/game");
        write(&repo.join("assets/tracked.bin"), &bytes);
        write(&repo.join("out/untracked.bin"), &bytes);
        let git = crate::platform::current()
            .git()
            .expect("this test needs git installed");
        for args in [&["init", "-q"][..], &["add", "assets/tracked.bin"][..]] {
            let status = std::process::Command::new(&git)
                .args(args)
                .current_dir(&repo)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
        }
        let report = find(
            "t",
            &root,
            &root,
            Some(&git),
            &policy_for(&root),
            1024,
            &AtomicBool::new(false),
            &|_| {},
        );
        let copies = &report.groups[0].copies;
        let tracked = copies
            .iter()
            .find(|c| c.path.ends_with("tracked.bin") && !c.path.ends_with("untracked.bin"))
            .unwrap();
        assert!(!tracked.removable());
        assert!(tracked.stays_because.as_deref().unwrap().contains("Git"));
        let untracked = copies
            .iter()
            .find(|c| c.path.ends_with("untracked.bin"))
            .unwrap();
        assert!(untracked.stays_because.is_none());
    }

    /// Two names for one file and an independent copy: removing one name frees nothing.
    #[cfg(unix)]
    #[test]
    fn a_name_whose_file_has_another_name_frees_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let bytes = content(19);
        write(&root.join("a/original.bin"), &bytes);
        write(&root.join("b/linked.bin"), &bytes);
        fs::create_dir_all(root.join("c")).unwrap();
        fs::hard_link(root.join("b/linked.bin"), root.join("c/also.bin")).unwrap();
        // The original is older, so it stays; the only copy on offer is a name whose file the
        // other name keeps, which frees nothing, so there is nothing to list.
        let report = run(&root, &root);
        assert!(report.groups.is_empty(), "{:?}", report.groups);
    }

    /// The root arrives canonicalized; the home folder may not. Application data must still be
    /// recognised as such however each is spelled.
    #[cfg(unix)]
    #[test]
    fn application_data_is_recognised_whatever_spelling_the_home_folder_has() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap().join("real-home");
        let bytes = content(13);
        write(&real.join("Downloads/a.bin"), &bytes);
        write(&real.join("Library/App/a.bin"), &bytes);
        write(&real.join(".tool/a.bin"), &bytes);
        let link = dir.path().join("home-link");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        // Root canonical, home through the link.
        let report = find(
            "t",
            &real,
            &link,
            None,
            &policy_for(&real),
            1024,
            &AtomicBool::new(false),
            &|_| {},
        );
        let offered: Vec<&str> = report
            .groups
            .iter()
            .flat_map(|g| g.copies.iter())
            .filter(|c| c.removable())
            .map(|c| c.path.as_str())
            .collect();
        assert_eq!(offered, [real.join("Downloads/a.bin").to_str().unwrap()]);
    }

    #[test]
    fn a_group_with_nothing_to_offer_is_not_listed() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        write(&home.join("A.app/Contents/x"), &content(4));
        write(&home.join("B.app/Contents/x"), &content(4));
        assert!(run(&home, &home).groups.is_empty());
    }

    #[test]
    fn choosing_another_copy_to_keep_offers_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("a"), &content(6));
        write(&root.join("b"), &content(6));
        let mut report = run(&root, &root);
        let kept = report.groups[0]
            .copies
            .iter()
            .find(|c| c.keep)
            .unwrap()
            .target_id
            .clone();
        let other = report.groups[0]
            .copies
            .iter()
            .find(|c| !c.keep)
            .unwrap()
            .target_id
            .clone();
        assert!(report.keep(&other));
        let now: Vec<_> = report.groups[0]
            .copies
            .iter()
            .map(|c| (c.target_id.clone(), c.keep))
            .collect();
        assert!(now.contains(&(other.clone(), true)));
        assert!(now.contains(&(kept.clone(), false)));
        // Keeping the kept copy, or an unknown one, changes nothing.
        assert!(!report.keep(&other));
        assert!(!report.keep("nope"));
    }

    #[test]
    fn the_targets_tie_every_offered_copy_to_the_one_that_stays() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("a"), &content(2));
        write(&root.join("b"), &content(2));
        write(&root.join("c"), &content(2));
        let report = run(&root, &root);
        let result = report.scan_result();
        assert_eq!(result.category, Category::DuplicateFiles);
        let kept = report.groups[0].copies.iter().find(|c| c.keep).unwrap();
        let offered: Vec<_> = result
            .targets
            .iter()
            .filter(|t| t.risk == RiskLevel::Medium)
            .collect();
        assert_eq!(offered.len(), 2);
        for t in &offered {
            assert_eq!(t.duplicate_of.as_ref().unwrap().path, kept.path);
            assert!(objection(&t.path_buf(), t.duplicate_of.as_ref().unwrap()).is_none());
        }
        let protected = result
            .targets
            .iter()
            .filter(|t| t.risk == RiskLevel::Protected)
            .count();
        assert_eq!(protected, 1);
    }

    #[test]
    fn removal_is_refused_once_the_copy_that_stays_changes_or_goes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("a"), &content(8));
        write(&root.join("b"), &content(8));
        let report = run(&root, &root);
        let result = report.scan_result();
        let target = result
            .targets
            .iter()
            .find(|t| t.risk == RiskLevel::Medium)
            .unwrap();
        let of = target.duplicate_of.clone().unwrap();

        // This copy edited into something else.
        let own = target.path_buf();
        let original = fs::read(&own).unwrap();
        fs::write(&own, b"now unique").unwrap();
        assert!(objection(&own, &of).unwrap().contains("this copy"));
        fs::write(&own, &original).unwrap();

        // The copy that stays removed.
        fs::remove_file(&of.path).unwrap();
        assert!(objection(&own, &of).unwrap().contains("gone"));
    }

    #[test]
    fn forgetting_removed_copies_drops_spent_groups() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("a"), &content(10));
        write(&root.join("b"), &content(10));
        let mut report = run(&root, &root);
        let offered: Vec<String> = report.groups[0]
            .copies
            .iter()
            .filter(|c| c.removable())
            .map(|c| c.target_id.clone())
            .collect();
        report.forget_removed(&offered);
        assert!(report.groups.is_empty());
        assert_eq!(report.reclaimable_bytes, 0);
    }

    #[test]
    fn a_cancelled_search_reports_nothing_as_found() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("a"), &content(11));
        write(&root.join("b"), &content(11));
        let report = find(
            "t",
            &root,
            &root,
            None,
            &policy_for(&root),
            1024,
            &AtomicBool::new(true),
            &|_| {},
        );
        assert_eq!(report.status, DiskScanStatus::Cancelled);
        assert!(report.groups.is_empty());
    }
}
