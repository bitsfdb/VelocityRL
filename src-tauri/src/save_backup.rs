/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Keeps dated copies of the game's save file (presets live in it), so a preset
//! reset can always be undone by copying one back while the game is closed.
//! It only reads the save and never changes it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

const KEEP: usize = 40;
const EVERY: Duration = Duration::from_secs(300);

#[cfg(not(target_os = "linux"))]
fn save_dir() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    let dir = PathBuf::from(profile)
        .join("Documents").join("My Games").join("Rocket League")
        .join("TAGame").join("SaveDataEpic").join("DBE_Production");
    dir.is_dir().then_some(dir)
}

/// Linux: the save lives inside the Wine/Proton prefix the game runs in. When
/// more than one prefix has one (Steam and Epic, say), the most recently
/// written is the one being played.
#[cfg(target_os = "linux")]
fn save_dir() -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for docs in crate::linux_env::all_documents_dirs() {
        for sub in ["SaveDataEpic", "SaveData"] {
            let dir = docs.join("My Games/Rocket League/TAGame").join(sub).join("DBE_Production");
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            let newest = entries
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".save"))
                .filter_map(|e| e.metadata().ok()?.modified().ok())
                .max()
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            if best.as_ref().map_or(true, |(t, _)| newest > *t) {
                best = Some((newest, dir));
            }
        }
    }
    best.map(|(_, d)| d)
}

fn backup_dir() -> PathBuf {
    crate::psynet::config_dir().join("save_backups")
}

/// Which of `names` (oldest first) to delete so that `keep` remain.
fn excess(names: &[String], keep: usize) -> Vec<String> {
    names.iter().take(names.len().saturating_sub(keep)).cloned().collect()
}

fn hash_of(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(format!("{:x}", Sha256::digest(&bytes)))
}

/// Copies every `.save` file that changed since its last copy. The names carry
/// the time, so sorting them puts the oldest first.
fn backup_once(last: &mut HashMap<String, String>) {
    let (Some(src), dest) = (save_dir(), backup_dir()) else { return };
    if std::fs::create_dir_all(&dest).is_err() {
        return;
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let Ok(entries) = std::fs::read_dir(&src) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".save") {
            continue;
        }
        let Some(hash) = hash_of(&path) else { continue };
        if last.get(&name) == Some(&hash) {
            continue;
        }
        if std::fs::copy(&path, dest.join(format!("{stamp}_{name}"))).is_ok() {
            crate::applog::event(&format!("save backup: copied {name}"));
            last.insert(name, hash);
        }
    }
    let mut names: Vec<String> = std::fs::read_dir(&dest)
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.sort();
    for old in excess(&names, KEEP) {
        let _ = std::fs::remove_file(dest.join(old));
    }
}

/// Backs up now, then every few minutes for as long as the app runs.
pub fn start() {
    std::thread::spawn(|| {
        let mut last = HashMap::new();
        loop {
            backup_once(&mut last);
            std::thread::sleep(EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::excess;

    #[test]
    fn keeps_the_newest() {
        let names: Vec<String> = ["a", "b", "c", "d", "e"].iter().map(|s| s.to_string()).collect();
        assert_eq!(excess(&names, 3), vec!["a".to_string(), "b".to_string()]);
        assert!(excess(&names, 5).is_empty());
        assert!(excess(&names, 9).is_empty());
    }
}
