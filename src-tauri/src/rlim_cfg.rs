/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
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
static PENDING: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static ROTATION: AtomicUsize = AtomicUsize::new(0);

pub const KEYS: [&str; 41] = [
    "RLIM.MMR.v1",
    "RLIM.MMRSource.v1",
    "RLIM.MMRWho.v1",
    "RLIM.HudFps.v1",
    "RLIM.HudBall.v1",
    "RLIM.HudBallUnit.v1",
    "RLIM.HudR.v1",
    "RLIM.HudG.v1",
    "RLIM.HudB.v1",
    "RLIM.HudBallPos.v1",
    "RLIM.HudA.v1",
    "RLIM.BallImg.v1",
    "RLIM.BallSlots.v1",
    "RLIM.DecalImg.v1",
    "RLIM.DecalSlots.v1",
    "RLIM.DecalBody.v1",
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
    "RLIM.AutoGG.v1",
    "RLIM.AutoGGText.v1",
    "RLIM.PostQueue.v1",
    "RLIM.PostLeave.v1",
    "RLIM.BoostImg.v1",
    "RLIM.BoostSlots.v1",
    "RLIM.ScoreImg.v1",
    "RLIM.ScoreSlots.v1",
];

fn default_for(key: &str) -> &'static str {
    match key {
        "RLIM.MMR.v1" => "0",
        // "0" = real MMR, "1" = Fake Ranks MMR for the local player's own row.
        "RLIM.MMRSource.v1" => "1",
        // "1" only me, "2" only others, "3" everyone.
        "RLIM.MMRWho.v1" => "3",
        // "0" km/h, "1" mph.
        // HudBallPos: "0" top right (under the FPS counter), "1" top left.
        "RLIM.HudFps.v1" | "RLIM.HudBall.v1" | "RLIM.HudBallUnit.v1" | "RLIM.HudBallPos.v1" => "0",
        // HUD text color, 0-255 per channel (white).
        "RLIM.HudR.v1" | "RLIM.HudG.v1" | "RLIM.HudB.v1" => "255",
        // Ball speed opacity, 0-255 (36%).
        "RLIM.HudA.v1" => "92",
        "RLIM.AnonCars.v1" => "0",
        "RLIM.AutoGG.v1" | "RLIM.PostQueue.v1" => "0",
        "RLIM.AutoGGText.v1" => "gg",
        // "0" stay, "1" main menu, "2" free play.
        "RLIM.PostLeave.v1" => "0",
        _ => "",
    }
}

/// Every value the hooks read is a small number, or empty for "game default".
fn valid_value(key: &str, value: &str) -> bool {
    match key {
        "RLIM.MMR.v1" => matches!(value, "0" | "1"),
        "RLIM.MMRSource.v1" => matches!(value, "0" | "1"),
        "RLIM.MMRWho.v1" => matches!(value, "1" | "2" | "3"),
        "RLIM.HudFps.v1" | "RLIM.HudBall.v1" | "RLIM.HudBallUnit.v1" | "RLIM.HudBallPos.v1" => matches!(value, "0" | "1"),
        "RLIM.HudR.v1" | "RLIM.HudG.v1" | "RLIM.HudB.v1" | "RLIM.HudA.v1" => value.parse::<u8>().is_ok() && !value.starts_with('+'),
        "RLIM.AnonCars.v1" => matches!(value, "0" | "1" | "2" | "3"),
        "RLIM.AutoGG.v1" | "RLIM.PostQueue.v1" => matches!(value, "0" | "1"),
        "RLIM.PostLeave.v1" => matches!(value, "0" | "1" | "2"),
        "RLIM.AutoGGText.v1" => !value.is_empty() && value.len() <= 60 && value.bytes().all(|b| (0x20..0x7f).contains(&b)),
        // Image hashes: empty (off) or up to 16 hex characters.
        "RLIM.BallImg.v1" | "RLIM.DecalImg.v1" | "RLIM.BoostImg.v1" | "RLIM.ScoreImg.v1" => {
            value.len() <= 16 && value.bytes().all(|b| b.is_ascii_hexdigit())
        }
        // Slot codes present in a pack, e.g. "BD,BS" or "D,N".
        "RLIM.BallSlots.v1" | "RLIM.DecalSlots.v1" | "RLIM.ScoreSlots.v1" => {
            value.len() <= 20 && value.bytes().all(|b| b.is_ascii_uppercase() || b == b',')
        }
        // Blue (or both teams) and orange-only ("O" prefix) slots, comma-wrapped.
        "RLIM.BoostSlots.v1" => value.len() <= 40 && value.bytes().all(|b| b.is_ascii_uppercase() || b == b','),
        // Car body product ID the decal is for, or empty for any.
        "RLIM.DecalBody.v1" => value.len() <= 7 && value.bytes().all(|b| b.is_ascii_digit()),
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
            pending.push_back(key.to_string());
        }
    }
    let dir = crate::psynet::config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    std::fs::write(path(), json).map_err(|e| format!("Could not save settings: {e}"))?;
    crate::applog::event(&format!("rlim_cfg: saved {}", changes.keys().cloned().collect::<Vec<_>>().join(", ")));
    Ok(all)
}

/// The local player's real skill per playlist, from the proxy's real_skill.json:
/// `RLIM.RealMu.<playlist>` and `RLIM.RealPrevMu.<playlist>`. The hooks use them
/// when the MMR source is "Real" and Fake Ranks change the game's own values.
fn real_skill_lines() -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(crate::psynet::config_dir().join("real_skill.json")) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in v.get("skills").and_then(|s| s.as_array()).into_iter().flatten() {
        let Some(pl) = e.get("playlist").and_then(|p| p.as_i64()) else { continue };
        if let Some(mu) = e.get("mu").and_then(|m| m.as_f64()) {
            out.push((format!("RLIM.RealMu.{pl}"), format!("{mu:.4}")));
        }
        let prev = e.get("prev_mu").and_then(|m| m.as_f64()).map(|m| format!("{m:.4}")).unwrap_or_default();
        out.push((format!("RLIM.RealPrevMu.{pl}"), prev));
    }
    out
}

/// Queue the real-skill keys so the game gets new values right away.
pub fn real_skill_changed() {
    if let Ok(mut pending) = PENDING.lock() {
        for (key, _) in real_skill_lines() {
            if !pending.contains(&key) {
                pending.push_back(key);
            }
        }
    }
}

/// The next `KEY=VALUE` line for a `/rlim/cfg` request: a changed setting
/// first, otherwise the next key in the rotation (settings, then real skill).
pub fn next_line() -> String {
    let all = load();
    let real = real_skill_lines();
    let lookup = |key: &str| -> String {
        all.get(key).cloned()
            .or_else(|| real.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
            .unwrap_or_default()
    };
    if let Some(key) = PENDING.lock().ok().and_then(|mut p| p.pop_front()) {
        return format!("{key}={}", lookup(&key));
    }
    let total = KEYS.len() + real.len();
    let i = ROTATION.fetch_add(1, Ordering::Relaxed) % total.max(1);
    let key = if i < KEYS.len() { KEYS[i].to_string() } else { real[i - KEYS.len()].0.clone() };
    format!("{key}={}", lookup(&key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_match_hook_protocol_order() {
        assert_eq!(KEYS[0], "RLIM.MMR.v1");
        assert_eq!(KEYS[1], "RLIM.MMRSource.v1");
        assert_eq!(KEYS[2], "RLIM.MMRWho.v1");
        assert_eq!(KEYS[3], "RLIM.HudFps.v1");
        assert_eq!(KEYS[4], "RLIM.HudBall.v1");
        assert_eq!(KEYS[5], "RLIM.HudBallUnit.v1");
        assert_eq!(KEYS[9], "RLIM.HudBallPos.v1");
        assert_eq!(KEYS[10], "RLIM.HudA.v1");
        assert_eq!(KEYS[11], "RLIM.BallImg.v1");
        assert_eq!(KEYS[12], "RLIM.BallSlots.v1");
        assert_eq!(KEYS[13], "RLIM.DecalImg.v1");
        assert_eq!(KEYS[14], "RLIM.DecalSlots.v1");
        assert_eq!(KEYS[15], "RLIM.DecalBody.v1");
        assert_eq!(KEYS[16], "RLIM.AnonCars.v1");
        for s in 0..16 {
            assert_eq!(KEYS[17 + s], format!("RLIM.AnonLook.v1.{s}"));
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
        q.push_back("RLIM.AnonCars.v1".to_string());
        drop(q);
        assert!(next_line().starts_with("RLIM.AnonCars.v1="));
        let rotated = next_line();
        assert!(KEYS.iter().any(|k| rotated.starts_with(&format!("{k}="))));
    }
}
