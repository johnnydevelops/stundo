//! Desktop entry point (Windows, Linux, macOS).

// Release builds on Windows are GUI apps: no console window next to the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;

use std::path::PathBuf;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let data_dir = data_dir();
    log::info!("data dir: {}", data_dir.display());
    let lang = language();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    desktop::install(&data_dir);
    stundo::run(data_dir, &lang);
}

/// `UNTISX_DATA_DIR` if set, else the OS's per-user app data folder:
/// - Linux: `$XDG_DATA_HOME/stundo` (`~/.local/share/stundo`)
/// - macOS: `~/Library/Application Support/dev.johnnydevelops.Stundo`
/// - Windows: `%APPDATA%\johnnydevelops\Stundo\data`
fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("UNTISX_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let Some(dirs) = directories::ProjectDirs::from("dev", "johnnydevelops", "Stundo") else {
        // No home directory at all: keep the data next to the working directory.
        return PathBuf::from("stundo-data");
    };
    let dir = dirs.data_dir().to_path_buf();
    migrate_legacy(&dir);
    dir
}

/// Earlier development builds always used `~/.local/share/stundo`. On Linux that is the
/// same folder; elsewhere move it over once if the new folder doesn't exist yet.
fn migrate_legacy(dir: &std::path::Path) {
    let Some(legacy) =
        directories::BaseDirs::new().map(|b| b.home_dir().join(".local/share/stundo"))
    else {
        return;
    };
    if legacy == dir || !legacy.is_dir() || dir.exists() {
        return;
    }
    if let Some(parent) = dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::rename(&legacy, dir) {
        Ok(()) => log::info!("moved {} to {}", legacy.display(), dir.display()),
        Err(e) => log::warn!("could not move {}: {e}", legacy.display()),
    }
}

/// UI language: `LC_ALL` / `LC_MESSAGES` / `LANG` (Unix conventions), else the OS
/// setting (Windows/macOS user language).
fn language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.is_empty() && v != "C" && !v.starts_with("C.") && v != "POSIX")
        })
        .or_else(sys_locale::get_locale)
        .unwrap_or_default()
}
