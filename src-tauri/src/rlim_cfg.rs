//! In-game settings for the TAGame hooks (MMR display, car anonymization).
//!
//! The hooks poll `/rlim/cfg?k=<index>` every few seconds and store each
//! `KEY=VALUE` answer in the player's `UISavedValues`. The order of [`KEYS`]
//! is part of that protocol: it must match `CFG_KEYS` in the hook generator
//! (vrl_build_mmr/gen_hooks_mmr.py), which compiled the indices into TAGame.

use std::collections::BTreeMap;
use std::path::PathBuf;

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
    let dir = crate::psynet::config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    std::fs::write(path(), json).map_err(|e| format!("Could not save settings: {e}"))?;
    crate::applog::event(&format!("rlim_cfg: saved {}", changes.keys().cloned().collect::<Vec<_>>().join(", ")));
    Ok(all)
}

/// The `KEY=VALUE` line for `/rlim/cfg?k=<index>`, or None for an unknown index.
pub fn line_for_index(index: usize) -> Option<String> {
    let key = KEYS.get(index)?;
    let all = load();
    Some(format!("{key}={}", all.get(*key).map(String::as_str).unwrap_or("")))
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
}
