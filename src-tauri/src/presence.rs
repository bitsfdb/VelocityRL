/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Custom status: rewrites the rich presence text the game sends to Epic, so
//! friends see the player's own status line instead of the game's.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_LEN: usize = 120;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PresenceConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub appear_offline: bool,
}

fn path() -> PathBuf {
    crate::psynet::config_dir().join("presence.json")
}

pub fn load() -> PresenceConfig {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn clean_text(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_LEN)
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn save(cfg: PresenceConfig) -> Result<PresenceConfig, String> {
    let cfg = PresenceConfig { enabled: cfg.enabled, text: clean_text(&cfg.text), appear_offline: cfg.appear_offline };
    let json = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    std::fs::write(path(), json).map_err(|e| format!("Could not save status: {e}"))?;
    Ok(cfg)
}

/// The game's own presence update: `/epic/presence/v1/<deployment>/<account>/presence/<connection>`.
pub fn is_presence_update(method: &hyper::Method, path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    matches!(*method, hyper::Method::PATCH | hyper::Method::PUT | hyper::Method::POST)
        && p.starts_with("/epic/presence/v1/")
        && p.contains("/presence/")
}

fn is_rich_text_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k == "richtext" || k.ends_with("_richtext") || k == "rich_text" || k == "richpresence"
}

fn replace_status(value: &mut serde_json::Value, text: &str) -> usize {
    let mut changed = 0;
    let Some(obj) = value.as_object_mut() else { return 0 };
    if let Some(activity) = obj.get_mut("activity").and_then(|a| a.as_object_mut()) {
        if let Some(v) = activity.get_mut("value") {
            if v.is_string() {
                *v = serde_json::Value::String(text.to_string());
                changed += 1;
            }
        }
    }
    for (key, v) in obj.iter_mut() {
        if is_rich_text_key(key) && v.is_string() {
            *v = serde_json::Value::String(text.to_string());
            changed += 1;
        } else if key.eq_ignore_ascii_case("props") {
            changed += replace_props(v, text);
        }
    }
    changed
}

fn replace_props(props: &mut serde_json::Value, text: &str) -> usize {
    let mut changed = 0;
    match props {
        serde_json::Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                if is_rich_text_key(key) && v.is_string() {
                    *v = serde_json::Value::String(text.to_string());
                    changed += 1;
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items.iter_mut() {
                let Some(entry) = item.as_object_mut() else { continue };
                let is_rich = entry.get("key").and_then(|k| k.as_str()).is_some_and(is_rich_text_key);
                if is_rich {
                    if let Some(v) = entry.get_mut("value").filter(|v| v.is_string()) {
                        *v = serde_json::Value::String(text.to_string());
                        changed += 1;
                    }
                }
            }
        }
        _ => {}
    }
    changed
}

/// Presence state the game reports ("online", "away", ...) set to "offline".
fn set_offline(value: &mut serde_json::Value) -> usize {
    match value.as_object_mut().and_then(|o| o.get_mut("status")) {
        Some(v) if v.is_string() => {
            *v = serde_json::Value::String("offline".into());
            1
        }
        _ => 0,
    }
}

fn describe_shape(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| match v {
                    serde_json::Value::Object(_) | serde_json::Value::Array(_) => format!("{k}:{}", describe_shape(v)),
                    _ => k.clone(),
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        serde_json::Value::Array(items) => match items.first() {
            Some(first) => format!("[{}]", describe_shape(first)),
            None => "[]".into(),
        },
        _ => String::new(),
    }
}

/// Rewrite the status in a presence update body. Returns the new body, or
/// `None` to forward the original unchanged.
pub fn rewrite_body(body: &[u8]) -> Option<Vec<u8>> {
    static SHAPE_LOGGED: AtomicBool = AtomicBool::new(false);
    let cfg = load();
    let custom_text = cfg.enabled && !cfg.text.is_empty();
    if !custom_text && !cfg.appear_offline {
        return None;
    }
    let mut value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let mut changed = if custom_text { replace_status(&mut value, &cfg.text) } else { 0 };
    if cfg.appear_offline {
        changed += set_offline(&mut value);
    }
    if !SHAPE_LOGGED.swap(true, Ordering::Relaxed) {
        crate::applog::event(&format!(
            "presence: update fields {} -> replaced {changed}",
            describe_shape(&value)
        ));
    }
    if changed == 0 {
        return None;
    }
    serde_json::to_vec(&value).ok()
}

#[tauri::command]
pub fn get_presence_config() -> PresenceConfig {
    load()
}

#[tauri::command]
pub fn set_presence_config(config: PresenceConfig) -> Result<PresenceConfig, String> {
    save(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replaces_activity_and_rich_text_props() {
        let mut v = json!({
            "status": "online",
            "activity": {"value": "In Menus"},
            "props": {"EOS_RichText": "In Menus", "Other": "x"}
        });
        assert_eq!(replace_status(&mut v, "AFK"), 2);
        assert_eq!(v["activity"]["value"], "AFK");
        assert_eq!(v["props"]["EOS_RichText"], "AFK");
        assert_eq!(v["props"]["Other"], "x");
        assert_eq!(v["status"], "online");
    }

    #[test]
    fn replaces_key_value_prop_list() {
        let mut v = json!({"props": [{"key": "RichText", "value": "Ranked"}, {"key": "Map", "value": "DFH"}]});
        assert_eq!(replace_status(&mut v, "Hi"), 1);
        assert_eq!(v["props"][0]["value"], "Hi");
        assert_eq!(v["props"][1]["value"], "DFH");
    }

    #[test]
    fn appear_offline_sets_status() {
        let mut v = json!({"status": "online", "activity": {"value": "In Menus"}});
        assert_eq!(set_offline(&mut v), 1);
        assert_eq!(v["status"], "offline");
        assert_eq!(v["activity"]["value"], "In Menus");
    }

    #[test]
    fn leaves_unknown_shapes_alone() {
        let mut v = json!({"status": "online", "conn": {"id": "a"}});
        assert_eq!(replace_status(&mut v, "Hi"), 0);
    }

    #[test]
    fn matches_only_presence_writes() {
        let p = "/epic/presence/v1/da32/0ca0/presence/aa80%23sub";
        assert!(is_presence_update(&hyper::Method::PATCH, p));
        assert!(!is_presence_update(&hyper::Method::GET, p));
        assert!(!is_presence_update(&hyper::Method::PATCH, "/epic/oauth/v2/token"));
    }

    #[test]
    fn clean_text_strips_controls_and_caps_length() {
        assert_eq!(clean_text("  hi\n there "), "hi there");
        assert_eq!(clean_text(&"a".repeat(500)).len(), MAX_LEN);
    }
}
