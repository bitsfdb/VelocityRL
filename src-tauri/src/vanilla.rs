/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Vanilla switch for the patched game files.
//!
//! Every function VelocityRL changes in TAGame/ProjectX first reads
//! `TAGame\Config\VelocityRL_enabled.txt` (once per game launch). "1" runs the
//! VelocityRL code; anything else, or no file, runs the original Rocket League
//! code. Only the app writes the file: "1" while its proxy runs, "0" when the
//! proxy stops or the app closes, so Rocket League started without VelocityRL
//! behaves like the normal game.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FILE_NAME: &str = "VelocityRL_enabled.txt";

static FLAG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// `<install>\TAGame\Config\VelocityRL_enabled.txt` for a configured game
/// folder (the CookedPCConsole folder, or the install root).
pub fn flag_path_for(game_dir: &Path) -> PathBuf {
    let is_cooked = game_dir
        .file_name()
        .map(|n| n.to_string_lossy().eq_ignore_ascii_case("CookedPCConsole"))
        .unwrap_or(false);
    let config = if is_cooked {
        game_dir.parent().map(|p| p.join("Config")).unwrap_or_else(|| game_dir.join("Config"))
    } else if game_dir.join("TAGame").is_dir() {
        game_dir.join("TAGame").join("Config")
    } else {
        game_dir.join("Config")
    };
    config.join(FILE_NAME)
}

/// A file next to the flag, in the game's `Config` folder.
pub fn game_config_file(name: &str) -> Option<PathBuf> {
    let flag = FLAG_PATH.lock().ok()?.clone()?;
    flag.parent().filter(|d| d.is_dir()).map(|d| d.join(name))
}

/// Remember where the flag goes. Call once the game folder is known.
pub fn set_game_dir(game_dir: &Path) {
    if let Ok(mut p) = FLAG_PATH.lock() {
        *p = Some(flag_path_for(game_dir));
    }
    let file = remembered_path_file();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, flag_path_for(game_dir).to_string_lossy().as_bytes());
    crate::weather::set_game_dir(game_dir);
    crate::boost_file::set_game_dir(game_dir);
    crate::clock_image::set_game_dir(game_dir);
    crate::merge::set_game_dir(game_dir);
}

/// Read the game folder from the app's saved config (config.json).
pub fn init_from_config(app: &tauri::AppHandle) {
    use tauri::Manager;
    crate::weather::init(app);
    let Ok(dir) = app.path().app_config_dir() else { return };
    let Ok(text) = std::fs::read_to_string(dir.join("config.json")) else { return };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else { return };
    if let Some(gd) = val.get("game_dir").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
        set_game_dir(Path::new(gd));
    }
}

/// Write "1" (VelocityRL running) or "0" (vanilla).
pub fn write(enabled: bool) {
    // Switching off comes first: restoring modded files below can take long, and
    // the app may be killed before it finishes.
    if !enabled {
        write_flag(false);
    }
    crate::weather::follow(enabled);
    crate::boost_file::follow(enabled);
    crate::merge::follow(enabled);
    if enabled {
        write_flag(true);
    }
}

/// Where the watchdog process finds the flag: it has no app handle of its own.
fn remembered_path_file() -> PathBuf {
    crate::psynet::config_dir().join("vanilla_flag_path.txt")
}

/// Called by the watchdog when the app is gone without having switched off
/// (killed or crashed).
pub fn disable_after_app_exit() {
    let Ok(text) = std::fs::read_to_string(remembered_path_file()) else { return };
    let path = PathBuf::from(text.trim());
    // Only ever our own flag file, and only if it exists.
    if path.file_name().is_some_and(|n| n == FILE_NAME) && path.is_file() {
        let _ = std::fs::write(&path, "0");
    }
}

fn write_flag(enabled: bool) {
    let Some(path) = FLAG_PATH.lock().ok().and_then(|p| p.clone()) else { return };
    let Some(dir) = path.parent() else { return };
    if !dir.is_dir() {
        return;
    }
    match std::fs::write(&path, if enabled { "1" } else { "0" }) {
        Ok(()) => crate::applog::event(&format!("vanilla: {} -> {}", path.display(), if enabled { 1 } else { 0 })),
        Err(e) => crate::applog::event(&format!("vanilla: could not write {}: {e}", path.display())),
    }
}

#[cfg(test)]
#[path = "../local_tests/vanilla/tests.rs"]
mod tests;
