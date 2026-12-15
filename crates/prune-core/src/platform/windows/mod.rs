use std::path::PathBuf;

use super::{
    existing, existing_project_roots, ApplicationInfo, InUse, KnownPaths, PlatformService,
    ProtectedPaths, RelatedPath, StartupItem,
};
use crate::models::Platform;
use crate::Result;

mod accessories;
mod apps;
mod battery;
mod git;
mod gpu;
mod open_files;
mod rules;
mod startup;
pub mod uninstaller;

pub struct WindowsPlatform;

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

impl PlatformService for WindowsPlatform {
    fn battery(&self) -> Option<crate::models::BatteryStatus> {
        battery::read()
    }

    fn gpus(&self) -> Vec<crate::models::GpuStatus> {
        gpu::read()
    }

    fn accessory_batteries(&self) -> Vec<crate::models::AccessoryBattery> {
        accessories::read()
    }

    fn platform(&self) -> Platform {
        Platform::Windows
    }

    fn applications(&self, known: &KnownPaths) -> Result<Vec<ApplicationInfo>> {
        apps::list(known)
    }

    fn app_related_paths(&self, app: &ApplicationInfo, known: &KnownPaths) -> Vec<RelatedPath> {
        rules::related_paths(app, known)
    }

    fn in_use(&self, candidates: &[PathBuf]) -> InUse {
        open_files::in_use(candidates)
    }

    fn git(&self) -> Option<PathBuf> {
        git::locate()
    }

    fn startup_items(&self, known: &KnownPaths) -> Result<Vec<StartupItem>> {
        startup::list(known)
    }

    fn set_startup_enabled(&self, item: &StartupItem, enabled: bool) -> Result<()> {
        startup::set_enabled(item, enabled)
    }

    fn known_paths(&self) -> KnownPaths {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\"));
        let local = env_path("LOCALAPPDATA").or_else(dirs::cache_dir);
        let roaming = env_path("APPDATA").or_else(dirs::config_dir);
        KnownPaths {
            user_cache: local.clone().and_then(existing),
            user_logs: None,
            app_support: roaming.and_then(existing),
            local_app_data: local.and_then(existing),
            temp: std::env::temp_dir(),
            // The Recycle Bin is per-volume and hidden; handled by the platform, not as a path.
            trash: None,
            downloads: dirs::download_dir(),
            project_roots: existing_project_roots(&home),
            home,
        }
    }

    fn protected_paths(&self, known: &KnownPaths) -> ProtectedPaths {
        let home = &known.home;
        let system_drive = env_path("SystemDrive").unwrap_or_else(|| PathBuf::from("C:"));
        let windir = env_path("WINDIR").unwrap_or_else(|| system_drive.join("Windows"));
        let program_files =
            env_path("ProgramFiles").unwrap_or_else(|| system_drive.join("Program Files"));
        let program_files_x86 = env_path("ProgramFiles(x86)")
            .unwrap_or_else(|| system_drive.join("Program Files (x86)"));
        let program_data =
            env_path("ProgramData").unwrap_or_else(|| system_drive.join("ProgramData"));
        let local = known
            .local_app_data
            .clone()
            .unwrap_or_else(|| home.join("AppData\\Local"));
        let roaming = known
            .app_support
            .clone()
            .unwrap_or_else(|| home.join("AppData\\Roaming"));

        ProtectedPaths {
            allowed_roots: vec![home.clone(), known.temp.clone()],
            exact: vec![
                home.clone(),
                home.join("AppData"),
                local.clone(),
                roaming.clone(),
                home.join("AppData\\LocalLow"),
                local.join("Temp"),
                home.join("Documents"),
                home.join("Desktop"),
                home.join("Downloads"),
                home.join("Pictures"),
                home.join("Videos"),
                home.join("Music"),
                home.join("OneDrive"),
                known.temp.clone(),
            ],
            trees: vec![
                windir,
                program_files,
                program_files_x86,
                program_data,
                system_drive.join("System Volume Information"),
                system_drive.join("$Recycle.Bin"),
                system_drive.join("Recovery"),
                system_drive.join("Boot"),
                home.join(".ssh"),
                home.join(".gnupg"),
                home.join(".aws"),
                home.join(".kube"),
                home.join("NTUSER.DAT"),
                local.join("Microsoft\\Credentials"),
                roaming.join("Microsoft\\Credentials"),
                roaming.join("Microsoft\\Crypto"),
                roaming.join("Microsoft\\Protect"),
                roaming.join("Microsoft\\SystemCertificates"),
                local.join("Microsoft\\Windows"),
                local.join("Packages"),
                home.join("OneDrive"),
            ],
            app_bundle_roots: vec![],
        }
    }
}

/// Where applications keep their own data in the home folder (`%APPDATA%`, `%LOCALAPPDATA%`
/// and `LocalLow` all live under it). A file in here belongs to the application that put it
/// there, however much it looks like a stray copy.
pub(crate) fn app_data_roots(home: &std::path::Path) -> Vec<PathBuf> {
    // `%APPDATA%` and `%LOCALAPPDATA%` can be redirected away from the profile, and then hold
    // application data `AppData` does not. Where they sit inside the profile's own `AppData`
    // they add nothing, and must not be added: `%LOCALAPPDATA%` holds `Temp`, which is where
    // the system puts everyone's temporary folders, not only applications' data.
    let profile = dirs::home_dir().map(|h| h.join("AppData"));
    let mut roots = vec![home.join("AppData")];
    for redirected in [dirs::data_dir(), dirs::data_local_dir()]
        .into_iter()
        .flatten()
    {
        let inside_profile = profile.as_ref().is_some_and(|p| redirected.starts_with(p));
        if !inside_profile && !roots.contains(&redirected) {
            roots.push(redirected);
        }
    }
    roots
}
