//! Duplicate files: a read-only search whose copies are removed through the cleanup pipeline.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use prune_core::analyzer::duplicates::{self, DuplicateProgress, DuplicateReport};
use prune_core::analyzer::DiskScanStatus;
use prune_core::models::{ScanSession, ScanStatus};
use prune_core::sync::LockExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use crate::error::{CommandError, CommandResult};
use crate::events;
use crate::state::{DuplicatesEntry, ScanEntry};
use crate::AppState;

/// Sent with `prune://duplicates-completed`; the report itself is fetched with
/// `disk_get_duplicates`, since it can list thousands of copies.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicatesFinished {
    pub scan_id: String,
    pub status: DiskScanStatus,
}

/// The session for a duplicate search, rebuilt from its report when the cleanup sessions have
/// moved on and dropped it, so a search the user still sees can still be previewed.
pub(crate) fn duplicates_session(state: &AppState, scan_id: &str) -> Option<ScanSession> {
    let report = state
        .duplicates
        .lock_recover()
        .get(scan_id)?
        .report
        .clone()?;
    let session = session_of(&report);
    state.scans.lock_recover().insert(
        scan_id.to_string(),
        ScanEntry {
            cancel: Arc::new(AtomicBool::new(false)),
            session: Some(session.clone()),
        },
    );
    Some(session)
}

/// The copies as a scan session, so `cleaner_preview` and `cleaner_execute` handle them.
fn session_of(report: &DuplicateReport) -> ScanSession {
    let mut session = ScanSession {
        id: report.scan_id.clone(),
        status: match report.status {
            DiskScanStatus::Running => ScanStatus::Running,
            DiskScanStatus::Completed => ScanStatus::Completed,
            DiskScanStatus::Cancelled => ScanStatus::Cancelled,
        },
        started_at: report.started_at,
        finished_at: Some(chrono::Utc::now()),
        results: vec![report.scan_result()],
        total_bytes: 0,
        total_files: 0,
        protected_bytes: 0,
    };
    session.recompute_totals();
    session
}

/// Starts a read-only search for identical files under `root` (defaults to the home folder),
/// comparing files of at least `min_bytes` (default 1 MiB). Emits
/// `prune://duplicates-progress` and `prune://duplicates-completed`.
#[tauri::command]
pub fn disk_find_duplicates<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    root: Option<String>,
    min_bytes: Option<u64>,
) -> CommandResult<String> {
    let engine = state.engine();
    let root: PathBuf = match root {
        Some(r) if !r.trim().is_empty() => PathBuf::from(r.trim()),
        _ => engine.known_paths().home.clone(),
    };
    if !root.is_absolute() {
        return Err(CommandError::new("invalid_path", "path must be absolute"));
    }
    if !root.is_dir() {
        return Err(CommandError::new("invalid_path", "path is not a directory"));
    }
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    let min_bytes = min_bytes.unwrap_or(duplicates::DEFAULT_MIN_BYTES);

    let scan_id = uuid::Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    state.duplicates.lock_recover().insert(
        scan_id.clone(),
        DuplicatesEntry {
            cancel: cancel.clone(),
            report: None,
        },
    );

    let id = scan_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let progress_app = app.clone();
        let on_progress = move |p: DuplicateProgress| {
            let _ = progress_app.emit(events::DUPLICATES_PROGRESS, &p);
        };
        let home = engine.known_paths().home.clone();
        let git = engine.platform().git();
        let report = duplicates::find(
            &id,
            &root,
            &home,
            git.as_deref(),
            engine.policy(),
            min_bytes,
            &cancel,
            &on_progress,
        );
        let finished = DuplicatesFinished {
            scan_id: id.clone(),
            status: report.status,
        };
        if let Some(state) = app.try_state::<AppState>() {
            state.scans.lock_recover().insert(
                id.clone(),
                ScanEntry {
                    cancel: Arc::new(AtomicBool::new(false)),
                    session: Some(session_of(&report)),
                },
            );
            if let Some(entry) = state.duplicates.lock_recover().get_mut(&id) {
                entry.report = Some(report);
            }
        }
        let _ = app.emit(events::DUPLICATES_COMPLETED, &finished);
    });
    Ok(scan_id)
}

#[tauri::command]
pub fn disk_cancel_duplicates(state: State<'_, AppState>, scan_id: String) -> CommandResult<()> {
    let entries = state.duplicates.lock_recover();
    let entry = entries
        .get(&scan_id)
        .ok_or_else(|| CommandError::new("unknown_scan", scan_id.clone()))?;
    entry.cancel.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn disk_get_duplicates(
    state: State<'_, AppState>,
    scan_id: String,
) -> CommandResult<DuplicateReport> {
    let entries = state.duplicates.lock_recover();
    let entry = entries
        .get(&scan_id)
        .ok_or_else(|| CommandError::new("unknown_scan", scan_id.clone()))?;
    entry
        .report
        .clone()
        .ok_or_else(|| CommandError::new("scan_running", "search not finished"))
}

/// Makes `target_id` the copy that stays in its group. The session is rebuilt, so a preview
/// made afterwards refuses that copy and offers the one that stayed before. A preview made
/// before still carries the copy it was compared with, and is checked against that.
#[tauri::command]
pub fn disk_keep_duplicate(
    state: State<'_, AppState>,
    scan_id: String,
    target_id: String,
) -> CommandResult<DuplicateReport> {
    let report = {
        let mut entries = state.duplicates.lock_recover();
        let report = entries
            .get_mut(&scan_id)
            .ok_or_else(|| CommandError::new("unknown_scan", scan_id.clone()))?
            .report
            .as_mut()
            .ok_or_else(|| CommandError::new("scan_running", "search not finished"))?;
        if !report.keep(&target_id) {
            return Err(CommandError::new(
                "cannot_keep",
                "that copy is not part of this search or stays already",
            ));
        }
        report.clone()
    };
    state.scans.lock_recover().insert(
        scan_id,
        ScanEntry {
            cancel: Arc::new(AtomicBool::new(false)),
            session: Some(session_of(&report)),
        },
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use prune_core::models::RiskLevel;
    use prune_core::{platform::ProtectedPaths, safety::SafetyPolicy};

    #[test]
    fn the_session_offers_copies_and_refuses_the_one_that_stays() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let bytes: Vec<u8> = (0..4096u32).map(|i| (i % 13) as u8).collect();
        std::fs::write(root.join("a"), &bytes).unwrap();
        std::fs::write(root.join("b"), &bytes).unwrap();
        let policy = SafetyPolicy::from_protected(ProtectedPaths {
            allowed_roots: vec![root.clone()],
            ..Default::default()
        });
        let report = duplicates::find(
            "dup",
            &root,
            &root,
            None,
            &policy,
            1024,
            &AtomicBool::new(false),
            &|_| {},
        );
        let session = session_of(&report);
        assert_eq!(session.id, "dup");
        assert_eq!(session.status, ScanStatus::Completed);
        let risks: Vec<RiskLevel> = session.results[0].targets.iter().map(|t| t.risk).collect();
        assert_eq!(risks.len(), 2);
        assert!(risks.contains(&RiskLevel::Protected));
        assert!(risks.contains(&RiskLevel::Medium));
    }
}
