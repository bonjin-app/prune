//! [`PruneEngine`] ties platform, safety, providers and deletion together.
//! It is stateless with respect to sessions; the caller (desktop app, CLI) stores
//! [`ScanSession`]s and [`CleanupPlan`]s and passes them back in.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

use chrono::Utc;
use rayon::prelude::*;

use crate::analyzer::duplicates;
use crate::fs;
use crate::models::{
    BlockedTarget, CleanupPlan, CleanupProgress, CleanupResult, CleanupStatus, CleanupTarget,
    DeleteMode, FailedTarget, OperationRecord, ProviderInfo, RiskLevel, ScanProgress, ScanSession,
    TargetKind,
};
use crate::ops::OperationLog;
use crate::platform::{self, KnownPaths, PlatformService};
use crate::providers::ProviderRegistry;
use crate::safety::git_tracked::{self, GitEvidence};
use crate::safety::SafetyPolicy;
use crate::scan::{ScanRequest, Scanner};
use crate::Result;

pub struct PruneEngine {
    platform: Box<dyn PlatformService>,
    known: KnownPaths,
    policy: SafetyPolicy,
    registry: ProviderRegistry,
    custom_issues: Vec<crate::providers::CustomIssue>,
}

impl PruneEngine {
    /// Engine for the running OS with the built-in providers and default settings.
    pub fn new() -> Self {
        Self::with_parts(platform::current(), ProviderRegistry::with_defaults())
    }

    /// Engine for the running OS, honouring the user's settings and their `providers.json`.
    ///
    /// `data_dir` is where both live. Problems with the providers file are kept on the engine
    /// rather than returned, because a bad entry must not stop the app from starting — but the
    /// user still has to be told, so nothing silently finds less than it should.
    pub fn configured(settings: &crate::settings::Settings, data_dir: &std::path::Path) -> Self {
        let platform = platform::current();
        let known = platform.known_paths();
        let built_in = ProviderRegistry::built_in_ids();
        let built_in: Vec<&str> = built_in.iter().map(String::as_str).collect();
        let loaded = crate::providers::custom::load(data_dir, &built_in);

        let mut engine =
            Self::with_parts(platform, ProviderRegistry::with_custom(loaded.providers));
        let configured = settings.sanitized_roots(&known.home);
        if !configured.is_empty() {
            engine.known.project_roots = configured;
        }
        engine.protect(&settings.protected_paths);
        engine.custom_issues = loaded.issues;
        engine
    }

    /// Never removes `paths`, anything inside them, or anything that contains one of them.
    /// Replaces whatever was protected this way before.
    pub fn protect(&mut self, paths: &[PathBuf]) {
        self.policy = self.policy.clone().with_user_protected(paths);
    }

    /// Refuses every removal from now on, with `reason`. For when the settings that hold the
    /// user's protections could not be read: what they protect is then unknown, and guessing
    /// "nothing" could remove exactly what they meant to keep.
    pub fn refuse_all_removal(&mut self, reason: impl Into<String>) {
        self.policy = self.policy.clone().refusing_all(reason);
    }

    /// Anything wrong with the user's `providers.json`.
    pub fn custom_provider_issues(&self) -> &[crate::providers::CustomIssue] {
        &self.custom_issues
    }

    /// Engine for the running OS, honouring the user's settings.
    ///
    /// Configured project roots replace the guessed ones entirely, so a user who names their
    /// code directories never has an unrelated tree walked.
    pub fn with_settings(settings: &crate::settings::Settings) -> Self {
        let mut engine = Self::new();
        let configured = settings.sanitized_roots(&engine.known.home);
        if !configured.is_empty() {
            engine.known.project_roots = configured;
        }
        engine.protect(&settings.protected_paths);
        engine
    }

    /// Whether the project roots came from settings rather than from guessing.
    pub fn project_roots_are_configured(&self, settings: &crate::settings::Settings) -> bool {
        !settings.sanitized_roots(&self.known.home).is_empty()
    }

    /// Engine with a custom platform (tests, sandboxes) and provider set.
    pub fn with_parts(platform: Box<dyn PlatformService>, registry: ProviderRegistry) -> Self {
        let known = platform.known_paths();
        let policy = SafetyPolicy::for_platform(platform.as_ref(), &known);
        Self {
            platform,
            known,
            policy,
            registry,
            custom_issues: Vec::new(),
        }
    }

    pub fn platform(&self) -> &dyn PlatformService {
        self.platform.as_ref()
    }

    pub fn known_paths(&self) -> &KnownPaths {
        &self.known
    }

    pub fn policy(&self) -> &SafetyPolicy {
        &self.policy
    }

    pub fn registry(&self) -> &ProviderRegistry {
        &self.registry
    }

    pub fn providers(&self) -> Vec<ProviderInfo> {
        self.registry.infos(&self.known)
    }

    /// Installed applications without sizes.
    pub fn applications(&self) -> Result<Vec<crate::platform::ApplicationInfo>> {
        crate::apps::list(self.platform.as_ref(), &self.known)
    }

    /// What Prune is allowed to read on this machine.
    pub fn permissions(&self) -> crate::platform::Permissions {
        self.platform.permissions(&self.known)
    }

    /// Opens the OS privacy settings so the user can grant the missing permission.
    pub fn open_privacy_settings(&self) -> Result<()> {
        self.platform.open_privacy_settings()
    }

    /// Programs that start by themselves.
    pub fn startup_items(&self) -> Result<Vec<crate::platform::StartupItem>> {
        self.platform.startup_items(&self.known)
    }

    /// Enable or disable a startup item. Reversible; nothing is deleted.
    pub fn set_startup_enabled(
        &self,
        item: &crate::platform::StartupItem,
        enabled: bool,
    ) -> Result<()> {
        self.platform.set_startup_enabled(item, enabled)
    }

    /// Application bundle plus leftovers, measured and risk-classified.
    pub fn app_detail(
        &self,
        app: &crate::platform::ApplicationInfo,
        cancel: &AtomicBool,
    ) -> crate::apps::AppDetail {
        crate::apps::detail(
            self.platform.as_ref(),
            &self.known,
            &self.policy,
            app,
            cancel,
        )
    }

    /// Blocking scan; run on a worker thread.
    pub fn scan(
        &self,
        scan_id: &str,
        request: &ScanRequest,
        cancel: Arc<AtomicBool>,
        on_progress: &(dyn Fn(ScanProgress) + Send + Sync),
    ) -> ScanSession {
        Scanner {
            known: &self.known,
            platform: self.platform.as_ref(),
            policy: &self.policy,
            registry: &self.registry,
        }
        .run(scan_id, request, cancel, on_progress)
    }

    /// Why `target` must be kept after all, if its provider asks for Git to be consulted and Git
    /// now tracks something in it, or cannot say. `git` is looked up at most once per call site.
    fn git_objection(
        &self,
        target: &CleanupTarget,
        git: &OnceLock<Option<PathBuf>>,
    ) -> Option<String> {
        // A duplicate copy has no provider in the registry; a file Git tracks must stay too.
        let guarded = target.duplicate_of.is_some()
            || self
                .registry
                .get(&target.provider_id)
                .is_some_and(|provider| provider.guarded_by_git());
        if !guarded {
            return None;
        }
        let git = git.get_or_init(|| self.platform.git());
        let evidence =
            git_tracked::inspect(git.as_deref(), &target.path_buf(), &AtomicBool::new(false));
        match evidence {
            GitEvidence::NotInRepository | GitEvidence::Untracked => None,
            GitEvidence::Tracked => Some("Git now tracks files in it".into()),
            GitEvidence::Repository => Some("it is now a Git repository".into()),
            GitEvidence::Unknown(reason) => Some(format!("could not check it with Git: {reason}")),
        }
    }

    /// Dry run. Resolves target ids against the session, validates every path, and reports what
    /// would be removed. Touches nothing.
    pub fn plan(
        &self,
        session: &ScanSession,
        target_ids: &[String],
        mode: DeleteMode,
    ) -> CleanupPlan {
        let mut targets: Vec<CleanupTarget> = Vec::new();
        let mut blocked: Vec<BlockedTarget> = Vec::new();
        let mut seen = std::collections::HashSet::new();

        // Asked once per guarded target, in parallel: a preview of a thousand build folders
        // should not wait for a thousand `git` runs one after another.
        let git = OnceLock::new();
        let objections: HashMap<&str, String> = target_ids
            .par_iter()
            .filter_map(|id| session.find_target(id))
            .filter(|target| target.risk != RiskLevel::Protected)
            .filter_map(|target| {
                self.git_objection(target, &git)
                    .map(|reason| (target.id.as_str(), reason))
            })
            .collect();

        for id in target_ids {
            if !seen.insert(id.as_str()) {
                continue;
            }
            let Some(target) = session.find_target(id) else {
                blocked.push(BlockedTarget {
                    target_id: id.clone(),
                    path: String::new(),
                    reason: "not part of this scan".into(),
                });
                continue;
            };
            if target.risk == RiskLevel::Protected {
                blocked.push(BlockedTarget {
                    target_id: id.clone(),
                    path: target.path.clone(),
                    reason: "protected".into(),
                });
                continue;
            }
            if let Some(reason) = target
                .duplicate_of
                .as_ref()
                .and_then(|of| duplicates::objection(&target.path_buf(), of))
            {
                blocked.push(BlockedTarget {
                    target_id: id.clone(),
                    path: target.path.clone(),
                    reason,
                });
                continue;
            }
            if let Some(reason) = objections.get(id.as_str()) {
                blocked.push(BlockedTarget {
                    target_id: id.clone(),
                    path: target.path.clone(),
                    reason: reason.clone(),
                });
                continue;
            }
            match self.policy.validate(&target.path_buf()) {
                Ok(_) => targets.push(target.clone()),
                Err(e) => blocked.push(BlockedTarget {
                    target_id: id.clone(),
                    path: target.path.clone(),
                    reason: e.to_string(),
                }),
            }
        }

        let total_bytes = targets.iter().map(|t| t.size_bytes).sum();
        let file_count = targets.iter().map(|t| t.file_count).sum();
        let directory_count = targets
            .iter()
            .filter(|t| t.kind == TargetKind::Directory)
            .count() as u64;

        CleanupPlan {
            id: uuid::Uuid::new_v4().to_string(),
            scan_id: session.id.clone(),
            mode,
            created_at: Utc::now(),
            targets,
            blocked,
            total_bytes,
            file_count,
            directory_count,
        }
    }

    /// Execute a plan. Every path is validated *again* immediately before removal.
    /// Targets flagged `permanent_only` are deleted permanently regardless of `plan.mode`.
    pub fn execute(
        &self,
        plan: &CleanupPlan,
        log: Option<&OperationLog>,
        on_progress: &(dyn Fn(CleanupProgress) + Send + Sync),
    ) -> Result<CleanupResult> {
        let started_at = Utc::now();
        let total = plan.targets.len();
        let mut removed_targets = 0usize;
        let mut removed_files = 0u64;
        let mut removed_bytes = 0u64;
        let mut failed: Vec<FailedTarget> = Vec::new();
        let git = OnceLock::new();

        for (i, target) in plan.targets.iter().enumerate() {
            let path = target.path_buf();
            let mode = if target.permanent_only {
                DeleteMode::Permanent
            } else {
                plan.mode
            };
            // Asked again immediately before removal: a plan can be minutes old, and a build
            // folder committed since then is no longer a build folder.
            // And for a duplicate, that the copy which stays is still there and still the same.
            let objection = target
                .duplicate_of
                .as_ref()
                .and_then(|of| duplicates::objection(&path, of))
                .or_else(|| self.git_objection(target, &git));
            let outcome = match objection {
                Some(reason) => Err(crate::PruneError::Kept(reason)),
                None => self
                    .policy
                    .validate(&path)
                    .and_then(|validated| fs::remove(&validated, mode)),
            };
            match outcome {
                Ok(_) => {
                    removed_targets += 1;
                    removed_files += target.file_count;
                    removed_bytes += target.size_bytes;
                    tracing::info!(path = %target.path, ?mode, "removed");
                }
                Err(e) => {
                    tracing::warn!(path = %target.path, error = %e, "failed to remove");
                    failed.push(FailedTarget {
                        target_id: target.id.clone(),
                        path: target.path.clone(),
                        error: e.to_string(),
                    });
                }
            }
            on_progress(CleanupProgress {
                plan_id: plan.id.clone(),
                done: i + 1,
                total,
                current_path: target.path.clone(),
                removed_bytes,
            });
        }

        let status = match (removed_targets, failed.len()) {
            (_, 0) => CleanupStatus::Success,
            (0, _) => CleanupStatus::Failed,
            _ => CleanupStatus::Partial,
        };
        let mut result = CleanupResult {
            operation_id: uuid::Uuid::new_v4().to_string(),
            plan_id: plan.id.clone(),
            mode: plan.mode,
            status,
            started_at,
            finished_at: Utc::now(),
            removed_targets,
            removed_files,
            removed_bytes,
            failed,
            log_error: None,
        };

        if let Some(log) = log {
            let mut providers: Vec<String> =
                plan.targets.iter().map(|t| t.provider_id.clone()).collect();
            providers.sort();
            providers.dedup();
            let title = self.title_for(&providers);
            let written = log.append(&OperationRecord {
                id: result.operation_id.clone(),
                at: result.finished_at,
                title,
                mode: plan.mode,
                status,
                removed_targets,
                removed_files,
                removed_bytes,
                failed_count: result.failed.len(),
                providers,
            });
            // The files are already gone. Failing here would report a successful cleanup as an
            // error and leave the user unsure whether to run it again, so the problem is
            // carried in the result instead.
            if let Err(e) = written {
                tracing::warn!(error = %e, "could not write the operation log");
                result.log_error = Some(e.to_string());
            }
        }
        Ok(result)
    }

    fn title_for(&self, providers: &[String]) -> String {
        match providers {
            [] => "Cleanup".to_string(),
            [one] => format!(
                "Clean {}",
                self.registry
                    .get(one)
                    .map(|p| p.name().to_string())
                    .unwrap_or_else(|| humanize(one))
            ),
            many => format!("Clean {} categories", many.len()),
        }
    }
}

/// `large_files` → `Large Files`.
fn humanize(id: &str) -> String {
    id.split('_')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Default for PruneEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use std::path::PathBuf;

    #[test]
    fn unusable_configured_roots_fall_back_to_the_guessed_ones() {
        let guessed = PruneEngine::new();
        let engine = PruneEngine::with_settings(&Settings {
            // Neither exists, and one is outside the home directory.
            project_roots: vec![
                PathBuf::from("/definitely/not/here"),
                PathBuf::from("relative"),
            ],
            ..Default::default()
        });
        assert_eq!(
            engine.known_paths().project_roots,
            guessed.known_paths().project_roots,
            "a bad setting must not silently disable the developer scan"
        );
        assert!(!engine.project_roots_are_configured(&Settings {
            project_roots: vec![PathBuf::from("/definitely/not/here")],
            ..Default::default()
        }));
    }

    #[test]
    fn default_settings_keep_the_guessed_roots() {
        let guessed = PruneEngine::new();
        let engine = PruneEngine::with_settings(&Settings::default());
        assert_eq!(
            engine.known_paths().project_roots,
            guessed.known_paths().project_roots
        );
    }
}
