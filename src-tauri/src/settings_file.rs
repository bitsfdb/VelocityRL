/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Gives the game its settings through files instead of web requests.
//!
//! Sending a batch of web requests stops the game for about 70 ms, so the
//! hooks' 3 s timer must not send any. It reads `VelocityRL_ver.txt`, and only
//! when that text changed does it read `VelocityRL_settings.txt`:
//! `KEY=VALUE~|~KEY=VALUE~|~`. The real items list has its own file, read only
//! when `RLIM.FItems` changed. A version starting with "M" also tells the game
//! that a one-time message is waiting on `/rlim/cfg`.

use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const VERSION_FILE: &str = "VelocityRL_ver.txt";
const SETTINGS_FILE: &str = "VelocityRL_settings.txt";
const ITEMS_FILE: &str = "VelocityRL_items.txt";
const END: &str = "~|~";

fn to_text(lines: &[(String, String)]) -> String {
    lines.iter().map(|(k, v)| format!("{k}={}{END}", v.replace(END, " "))).collect()
}

/// The settings text and the items list it refers to.
fn current() -> (String, String) {
    let (mut lines, items) = crate::rlim_cfg::file_lines();
    // Never empty: the game may take an empty file for a missing one.
    let items = if items.is_empty() { ",".to_string() } else { items };
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    items.hash(&mut hash);
    // "F" keys: the game compares these with what it uses and applies changes.
    let (title, recorded_title, loadout) = crate::proxy::recorded_for_game();
    lines.push(("RLIM.FTitle".to_string(), title));
    lines.push(("RLIM.FTRec".to_string(), recorded_title));
    lines.push(("RLIM.FLo".to_string(), loadout));
    lines.push(("RLIM.FItems".to_string(), format!("{:x}", hash.finish())));
    if let Some(name) = crate::proxy::name_for_game() {
        lines.push(("RLIM.FName".to_string(), name));
    }
    (to_text(&lines), items)
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    crate::presets_file::write_text(path, text)
}

/// Keep the files current while the proxy runs. Safe to call more than once.
pub fn start() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let mut version = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(1);
        let mut last: Option<(std::path::PathBuf, String, bool)> = None;
        let mut failed = false;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            if !crate::proxy::is_proxy_running() {
                continue;
            }
            let Some(settings) = crate::vanilla::game_config_file(SETTINGS_FILE) else { continue };
            crate::plugins::refresh_game_file();
            let (text, items) = current();
            let messages = crate::rlim_cfg::has_messages();
            let same = last.as_ref().is_some_and(|(p, t, m)| *p == settings && *t == text && *m == messages);
            // While messages wait the version keeps moving: one request fetches one message.
            if same && !messages {
                continue;
            }
            version += 1;
            let mark = if messages { "M" } else { "V" };
            // The version goes last: the game reads the rest only after it changes.
            let result = if last.as_ref().is_some_and(|(p, t, _)| *p == settings && *t == text) {
                Ok(())
            } else {
                write(&settings.with_file_name(ITEMS_FILE), &items).and_then(|()| write(&settings, &text))
            }
            .and_then(|()| write(&settings.with_file_name(VERSION_FILE), &format!("{mark}{version}")));
            match result {
                Ok(()) => {
                    last = Some((settings, text, messages));
                    failed = false;
                }
                Err(e) if !failed => {
                    crate::applog::event(&format!("settings file: could not write {e}"));
                    failed = true;
                }
                Err(_) => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::to_text;

    #[test]
    fn separator_never_appears_inside_a_value() {
        let lines = [("A".to_string(), "x~|~y=z".to_string()), ("B".to_string(), String::new())];
        assert_eq!(to_text(&lines), "A=x y=z~|~B=~|~");
    }
}
