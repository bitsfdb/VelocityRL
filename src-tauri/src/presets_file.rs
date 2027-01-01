/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Hands the player's `presets.data` to the game.
//!
//! The garage asks over `/rlim/cfg?presets=1`. The app writes the presets to
//! `TAGame\Config\VelocityRL_presets.txt` as `VRLP1|name|code|name|code`, and
//! the game reads the file once and deletes it.

use crate::loadout_code::{parse_presets, NamedLoadout};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

const FILE_NAME: &str = "VelocityRL_presets.txt";
const MARK: &str = "VRLP1|";
const SIZE_MAX: u64 = 4 * 1024 * 1024;

fn picked_file() -> PathBuf {
    crate::psynet::config_dir().join("presets_file.txt")
}

fn read_list(path: &Path) -> Vec<NamedLoadout> {
    if !std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= SIZE_MAX) {
        return Vec::new();
    }
    std::fs::read(path).map(|b| parse_presets(&String::from_utf8_lossy(&b))).unwrap_or_default()
}

fn is_presets_name(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    name.starts_with("preset") && name.ends_with(".data")
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// The newest file holding presets, from Downloads and app data folders.
fn find_file(downloads: Option<&Path>, app_data: Option<&Path>) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = downloads.map(entries).unwrap_or_default();
    found.retain(|p| is_presets_name(p));
    for vendor in app_data.map(entries).unwrap_or_default().into_iter().filter(|p| p.is_dir()) {
        found.push(vendor.join("data").join("presets.data"));
        found.extend(entries(&vendor).into_iter().map(|p| p.join("data").join("presets.data")));
    }
    let mut dated: Vec<(SystemTime, PathBuf)> =
        found.into_iter().filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p))).collect();
    dated.sort_by(|a, b| b.cmp(a));
    dated.into_iter().map(|(_, p)| p).find(|p| !read_list(p).is_empty())
}

fn to_text(list: &[NamedLoadout]) -> String {
    let parts: Vec<String> = list
        .iter()
        .map(|p| {
            let name: String = p.name.chars().map(|c| if c == '|' || c.is_control() { ' ' } else { c }).collect();
            format!("{name}|{}", p.code)
        })
        .collect();
    format!("{MARK}{}", parts.join("|"))
}

/// Plain bytes for ASCII; the game needs UTF-16 with a mark for anything else.
fn to_bytes(text: &str) -> Vec<u8> {
    if text.is_ascii() {
        return text.as_bytes().to_vec();
    }
    [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect()
}

fn write_for_game(target: &Path, list: &[NamedLoadout]) -> Result<(), String> {
    write_text(target, &to_text(list))
}

pub(crate) fn write_text(target: &Path, text: &str) -> Result<(), String> {
    // Renamed into place, so the game never reads half a file.
    let part = target.with_extension("part");
    std::fs::write(&part, to_bytes(text)).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, target).map_err(|e| format!("{}: {e}", target.display()))
}

/// Answer the garage: the player picks the file in a file window. The game
/// waits until the list is written; cancelling tells it to stop quietly.
pub fn send_to_game() {
    static OPEN: AtomicBool = AtomicBool::new(false);
    let Some(target) = crate::vanilla::game_config_file(FILE_NAME) else {
        crate::applog::event("presets: the game folder is not known yet");
        return;
    };
    if OPEN.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::fs::remove_file(&target);
    std::thread::spawn(move || {
        let result = match ask_for_file() {
            Some(file) => {
                let list = read_list(&file);
                crate::applog::event(&format!("presets: sent {} from {}", list.len(), file.display()));
                write_for_game(&target, &list)
            }
            None => write_text(&target, &format!("{MARK}!cancel")),
        };
        if let Err(e) = result {
            crate::applog::event(&format!("presets: could not write {e}"));
        }
        OPEN.store(false, Ordering::SeqCst);
    });
}

const TITLE: &str = "Choose presets.data";

/// The game is in front and the app is not, so Windows opens our file window
/// behind it. Wait for the window, then raise it above the game.
#[cfg(windows)]
fn bring_to_front() {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let title: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        // SAFETY: plain window calls; the title is NUL-terminated and outlives them.
        unsafe {
            let window = FindWindowW(std::ptr::null(), title.as_ptr());
            let mut owner = 0;
            if window.is_null() || GetWindowThreadProcessId(window, &mut owner) == 0 || owner != GetCurrentProcessId() {
                continue;
            }
            let front = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
            let own = GetCurrentThreadId();
            AttachThreadInput(own, front, 1);
            SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
            SetForegroundWindow(window);
            AttachThreadInput(own, front, 0);
            return;
        }
    }
}

fn ask_for_file() -> Option<PathBuf> {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    let app = crate::proxy::get_app_handle()?;
    let mut dialog = app.dialog().file().set_title(TITLE).add_filter("Presets", &["data"]);
    let last = std::fs::read_to_string(picked_file()).ok().map(|s| PathBuf::from(s.trim())).filter(|p| p.is_file());
    let known = last.or_else(|| find_file(app.path().download_dir().ok().as_deref(), app.path().data_dir().ok().as_deref()));
    if let Some(folder) = known.as_deref().and_then(Path::parent) {
        dialog = dialog.set_directory(folder);
    }
    #[cfg(windows)]
    std::thread::spawn(bring_to_front);
    let file = dialog.blocking_pick_file()?.into_path().ok()?;
    let _ = std::fs::write(picked_file(), file.to_string_lossy().as_bytes());
    Some(file)
}

/// Remember which file the garage imports. Returns how many presets it holds.
#[tauri::command]
pub fn presets_file_pick(path: String) -> Result<usize, String> {
    let count = read_list(Path::new(&path)).len();
    if count == 0 {
        return Err("No presets found in that file".into());
    }
    std::fs::write(picked_file(), &path).map_err(|e| format!("Could not save the choice: {e}"))?;
    Ok(count)
}

#[cfg(test)]
#[path = "../local_tests/presets_file/tests.rs"]
mod tests;
