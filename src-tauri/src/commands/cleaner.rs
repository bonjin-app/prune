use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use prune_core::models::{
    CleanupPlan, CleanupResult, DeleteMode, ProviderInfo, ScanProgress, ScanSession, ScanStatus,
};
use prune_core::scan::ScanRequest;
use prune_core::sync::LockExt;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use crate::error::{CommandError, CommandResult};
use crate::events;
use crate::state::ScanEntry;
use crate::AppState;

#[tauri::command]
pub fn cleaner_list_providers(state: State<'_, AppState>) -> CommandResult<Vec<ProviderInfo>> {
    Ok(state.engine().providers())
}

/// Starts a scan on a worker thread and returns its id immediately.
/// Progress arrives via `prune://scan-progress`; the finished session via `prune://scan-completed`.
#[tauri::command]
pub fn cleaner_start_scan<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    provider_ids: Option<Vec<String>>,
) -> CommandResult<String> {
    let scan_id = uuid::Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    state.scans.lock_recover().insert(
        scan_id.clone(),
        ScanEntry {
            cancel: cancel.clone(),
            session: None,
        },
    );

    let engine = state.engine();
    let request = ScanRequest { provider_ids };
    let id = scan_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let progress_app = app.clone();
        let on_progress = move |p: ScanProgress| {
            let _ = progress_app.emit(events::SCAN_PROGRESS, &p);
        };
        let session = engine.scan(&id, &request, cancel, &on_progress);
        if let Some(state) = app.try_state::<AppState>() {
            if let Some(entry) = state.scans.lock_recover().get_mut(&id) {
                entry.session = Some(session.clone());
            }
        }
        let _ = app.emit(events::SCAN_COMPLETED, &session);
    });

    Ok(scan_id)
}

#[tauri::command]
pub fn cleaner_cancel_scan(state: State<'_, AppState>, scan_id: String) -> CommandResult<()> {
    let scans = state.scans.lock_recover();
    let entry = scans
        .get(&scan_id)
        .ok_or_else(|| CommandError::new("unknown_scan", scan_id.clone()))?;
    entry.cancel.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn cleaner_get_scan(state: State<'_, AppState>, scan_id: String) -> CommandResult<ScanSession> {
    let scans = state.scans.lock_recover();
    let entry = scans
        .get(&scan_id)
        .ok_or_else(|| CommandError::new("unknown_scan", scan_id.clone()))?;
    entry
        .session
        .clone()
        .ok_or_else(|| CommandError::new("scan_running", "scan has not finished yet"))
}

/// Dry run. Nothing is removed.
#[tauri::command]
pub fn cleaner_preview(
    state: State<'_, AppState>,
    scan_id: String,
    target_ids: Vec<String>,
    mode: Option<DeleteMode>,
) -> CommandResult<CleanupPlan> {
    let stored = state
        .scans
        .lock_recover()
        .get(&scan_id)
        .map(|entry| entry.session.clone());
    let session = match stored {
        Some(session) => {
            session.ok_or_else(|| CommandError::new("scan_running", "scan has not finished yet"))?
        }
        None => super::duplicates_session(&state, &scan_id)
            .ok_or_else(|| CommandError::new("unknown_scan", scan_id.clone()))?,
    };
    if session.status == ScanStatus::Running {
        return Err(CommandError::new(
            "scan_running",
            "scan has not finished yet",
        ));
    }
    let plan = state
        .engine()
        .plan(&session, &target_ids, mode.unwrap_or_default());
    state
        .plans
        .lock_recover()
        .insert(plan.id.clone(), plan.clone());
    Ok(plan)
}

/// Executes a previously previewed plan. The plan id is the only input: paths never cross IPC
/// in this direction. A plan can be executed once.
#[tauri::command]
pub async fn cleaner_execute<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    plan_id: String,
) -> CommandResult<CleanupResult> {
    let plan = state
        .plans
        .lock_recover()
        .remove(&plan_id)
        .ok_or_else(|| CommandError::new("unknown_plan", plan_id.clone()))?;
    let scan_id = plan.scan_id.clone();
    if let Some(reason) = outdated_duplicates(&state, &plan) {
        return Err(CommandError::new("plan_outdated", reason));
    }
    let plan_target_ids: Vec<String> = plan.targets.iter().map(|t| t.id.clone()).collect();
    let engine = state.engine();
    let ops = state.ops.clone();
    let executing = state.executing.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _one_at_a_time = executing.lock_recover();
        let on_progress = |p: prune_core::models::CleanupProgress| {
            let _ = app.emit(events::CLEANUP_PROGRESS, &p);
        };
        engine.execute(&plan, Some(ops.as_ref()), &on_progress)
    })
    .await
    .map_err(|e| CommandError::new("join", e.to_string()))??;

    // Forget removed targets so the stored session (and any disk analysis) reflects reality.
    let failed: std::collections::HashSet<&str> =
        result.failed.iter().map(|f| f.target_id.as_str()).collect();
    let removed: Vec<String> = plan_target_ids
        .into_iter()
        .filter(|id| !failed.contains(id.as_str()))
        .collect();
    if let Some(entry) = state.scans.lock_recover().get_mut(&scan_id) {
        if let Some(session) = entry.session.as_mut() {
            for r in &mut session.results {
                r.targets.retain(|t| !removed.contains(&t.id));
                r.recompute_totals();
            }
            session.recompute_totals();
        }
    }
    if let Some(entry) = state.disks.lock_recover().get_mut(&scan_id) {
        if let Some(analysis) = entry.analysis.as_mut() {
            analysis.forget_removed(&removed);
        }
    }
    if let Some(entry) = state.duplicates.lock_recover().get_mut(&scan_id) {
        if let Some(report) = entry.report.as_mut() {
            report.forget_removed(&removed);
        }
    }
    // Free space is read on a timer, because enumerating volumes is expensive. This is the one
    // moment where a reading a few seconds old would be obviously wrong.
    state.monitor.invalidate_disks();
    Ok(result)
}

/// Why a plan of duplicate copies no longer matches the copies to keep, if it does not. A
/// preview made before **Keep this** moved the choice would remove the copy just chosen to
/// stay; the engine would allow it, because the other copy is still intact, but it is not what
/// the user now asks for.
fn outdated_duplicates(state: &AppState, plan: &CleanupPlan) -> Option<String> {
    if plan.targets.iter().all(|t| t.duplicate_of.is_none()) {
        return None;
    }
    let session = state
        .scans
        .lock_recover()
        .get(&plan.scan_id)
        .and_then(|entry| entry.session.clone())
        .or_else(|| super::duplicates_session(state, &plan.scan_id))?;
    let changed = plan.targets.iter().any(|planned| {
        let Some(of) = planned.duplicate_of.as_ref() else {
            return false;
        };
        match session.find_target(&planned.id) {
            Some(now) => {
                now.risk == prune_core::models::RiskLevel::Protected
                    || now.duplicate_of.as_ref().map(|d| &d.path) != Some(&of.path)
            }
            None => true,
        }
    });
    changed.then(|| "the copies to keep changed after this preview; review again".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::DuplicatesEntry;
    use prune_core::analyzer::duplicates;
    use prune_core::{platform::ProtectedPaths, safety::SafetyPolicy};

    /// A preview made before **Keep this** is refused; one made after is not.
    #[test]
    fn a_preview_from_before_keep_this_is_outdated() {
        let data = tempfile::tempdir().unwrap();
        let state = AppState::new(data.path());
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let bytes: Vec<u8> = (0..4096u32).map(|i| (i % 7) as u8).collect();
        std::fs::write(root.join("a"), &bytes).unwrap();
        std::fs::write(root.join("b"), &bytes).unwrap();
        let policy = SafetyPolicy::from_protected(ProtectedPaths {
            allowed_roots: vec![root.clone()],
            ..Default::default()
        });
        let mut report = duplicates::find(
            "dup",
            &root,
            &root,
            None,
            &policy,
            1024,
            &AtomicBool::new(false),
            &|_| {},
        );
        let offered = report.groups[0]
            .copies
            .iter()
            .find(|c| !c.keep)
            .unwrap()
            .target_id
            .clone();
        state.duplicates.lock_recover().insert(
            "dup".into(),
            DuplicatesEntry {
                cancel: Arc::new(AtomicBool::new(false)),
                report: Some(report.clone()),
            },
        );
        // The cleanup sessions dropped it: the preview rebuilds it from the report.
        let session = crate::commands::duplicates_session(&state, "dup").unwrap();
        let before =
            state
                .engine()
                .plan(&session, std::slice::from_ref(&offered), DeleteMode::Trash);
        assert_eq!(before.targets.len(), 1);
        assert!(outdated_duplicates(&state, &before).is_none());

        assert!(report.keep(&offered));
        state
            .duplicates
            .lock_recover()
            .get_mut("dup")
            .unwrap()
            .report = Some(report);
        let session = crate::commands::duplicates_session(&state, "dup").unwrap();
        assert!(outdated_duplicates(&state, &before).is_some());

        let other = session.results[0]
            .targets
            .iter()
            .find(|t| t.id != offered)
            .unwrap()
            .id
            .clone();
        let after = state.engine().plan(&session, &[other], DeleteMode::Trash);
        assert_eq!(after.targets.len(), 1);
        assert!(outdated_duplicates(&state, &after).is_none());
    }
}
