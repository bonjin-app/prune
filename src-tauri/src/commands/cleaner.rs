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
    let session = {
        let scans = state.scans.lock_recover();
        let entry = scans
            .get(&scan_id)
            .ok_or_else(|| CommandError::new("unknown_scan", scan_id.clone()))?;
        entry
            .session
            .clone()
            .ok_or_else(|| CommandError::new("scan_running", "scan has not finished yet"))?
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
    let plan_target_ids: Vec<String> = plan.targets.iter().map(|t| t.id.clone()).collect();
    let engine = state.engine();
    let ops = state.ops.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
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
