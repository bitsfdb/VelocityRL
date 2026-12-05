//! In-game settings for the TAGame hooks (MMR display, car anonymization).
//!
//! The hooks send a few `/rlim/cfg` requests every poll (about every 3 s) and
//! store each `KEY=VALUE` answer in the player's `UISavedValues`. Each answer
//! is the next setting the app changed, or else the next key in a rotation,
//! so a restarted game picks up every setting within about 20 seconds.

use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Keys changed in the app that the game has not been sent yet, oldest first.
static PENDING: Mutex<VecDeque<&'static str>> = Mutex::new(VecDeque::new());
static ROTATION: AtomicUsize = AtomicUsize::new(0);

pub const KEYS: [&str; 19] = [
    "RLIM.MMR.v1",
    "RLIM.MmrType.v1",
    "RLIM.AnonCars.v1",
    "RLIM.AnonLook.v1.0",
    "RLIM.AnonLook.v1.1",
    "RLIM.AnonLook.v1.2",
    "RLIM.AnonLook.v1.3",
    "RLIM.AnonLook.v1.4",
    "RLIM.AnonLook.v1.5",
    "RLIM.AnonLook.v1.6",
    "RLIM.AnonLook.v1.7",
    "RLIM.AnonLook.v1.8",
    "RLIM.AnonLook.v1.9",
    "RLIM.AnonLook.v1.10",
    "RLIM.AnonLook.v1.11",
    "RLIM.AnonLook.v1.12",
    "RLIM.AnonLook.v1.13",
    "RLIM.AnonLook.v1.14",
    "RLIM.AnonLook.v1.15",
];

fn default_for(key: &str) -> &'static str {
    match key {
        "RLIM.MMR.v1" => "0",
        "RLIM.MmrType.v1" => "1",
        "RLIM.AnonCars.v1" => "0",
        _ => "",
    }
}

/// Every value the hooks read is a small number, or empty for "game default".
fn valid_value(key: &str, value: &str) -> bool {
    match key {
        "RLIM.MMR.v1" => matches!(value, "0" | "1"),
        "RLIM.MmrType.v1" => matches!(value, "0" | "1"),
        "RLIM.AnonCars.v1" => matches!(value, "0" | "1" | "2" | "3"),
        k if k.starts_with("RLIM.AnonLook.v1.") => {
            value.is_empty() || (value.len() <= 7 && value.bytes().all(|b| b.is_ascii_digit()))
        }
        _ => false,
    }
}

fn path() -> PathBuf {
    crate::psynet::config_dir().join("rlim_cfg.json")
}

/// All settings, with defaults filled in for keys never saved.
pub fn load() -> BTreeMap<String, String> {
    let saved: BTreeMap<String, String> = std::fs::read_to_string(path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    KEYS.iter()
        .map(|k| {
            let v = saved
                .get(*k)
                .filter(|v| valid_value(k, v))
                .cloned()
                .unwrap_or_else(|| default_for(k).to_string());
            (k.to_string(), v)
        })
        .collect()
}

/// Merge `changes` into the saved settings. Unknown keys or invalid values
/// are rejected before anything is written.
pub fn save(changes: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    for (k, v) in changes {
        if !KEYS.contains(&k.as_str()) {
            return Err(format!("Unknown setting {k}"));
        }
        if !valid_value(k, v) {
            return Err(format!("Invalid value for {k}: {v:?}"));
        }
    }
    let mut all = load();
    for (k, v) in changes {
        all.insert(k.clone(), v.clone());
    }
    if let Ok(mut pending) = PENDING.lock() {
        for key in KEYS.iter().filter(|k| changes.contains_key(**k)) {
            pending.retain(|p| p != key);
            pending.push_back(key);
        }
    }
    let dir = crate::psynet::config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    std::fs::write(path(), json).map_err(|e| format!("Could not save settings: {e}"))?;
    crate::applog::event(&format!("rlim_cfg: saved {}", changes.keys().cloned().collect::<Vec<_>>().join(", ")));
    Ok(all)
}

/// The next `KEY=VALUE` line for a `/rlim/cfg` request: a changed setting
/// first, otherwise the next key in the rotation.
pub fn next_line() -> String {
    let key = PENDING.lock().ok().and_then(|mut p| p.pop_front()).unwrap_or_else(|| {
        KEYS[ROTATION.fetch_add(1, Ordering::Relaxed) % KEYS.len()]
    });
    let all = load();
    format!("{key}={}", all.get(key).map(String::as_str).unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_match_hook_protocol_order() {
        assert_eq!(KEYS[0], "RLIM.MMR.v1");
        assert_eq!(KEYS[1], "RLIM.MmrType.v1");
        assert_eq!(KEYS[2], "RLIM.AnonCars.v1");
        for s in 0..16 {
            assert_eq!(KEYS[3 + s], format!("RLIM.AnonLook.v1.{s}"));
        }
    }

    #[test]
    fn rejects_bad_values() {
        assert!(valid_value("RLIM.AnonCars.v1", "3"));
        assert!(!valid_value("RLIM.AnonCars.v1", "4"));
        assert!(valid_value("RLIM.AnonLook.v1.0", ""));
        assert!(valid_value("RLIM.AnonLook.v1.0", "4284"));
        assert!(!valid_value("RLIM.AnonLook.v1.0", "12;RLIM.MMR.v1=1"));
        assert!(!valid_value("RLIM.Name.v1", "x"));
    }

    #[test]
    fn changed_keys_are_sent_before_the_rotation() {
        let mut q = PENDING.lock().unwrap();
        q.clear();
        q.push_back("RLIM.AnonCars.v1");
        drop(q);
        assert!(next_line().starts_with("RLIM.AnonCars.v1="));
        let rotated = next_line();
        assert!(KEYS.iter().any(|k| rotated.starts_with(&format!("{k}="))));
    }
}
