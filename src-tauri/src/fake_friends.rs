/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Fake friends: Epic account IDs added to the friends list the game reads
//! (`GET /epic/friends/v1/<you>` -> `{"friends":[{"accountId",...}]}`). Only
//! the local player sees them; Epic's own account lookup gives their names.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FakeFriend {
    pub account_id: String,
    #[serde(default)]
    pub note: String,
    /// "online", "away", "dnd" or "offline".
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub in_game: bool,
    /// Activity line, e.g. "Ranked Doubles".
    #[serde(default)]
    pub activity: String,
}

fn default_status() -> String {
    "online".into()
}

fn path() -> PathBuf {
    crate::psynet::config_dir().join("fake_friends.json")
}

pub fn load() -> Vec<FakeFriend> {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(list: &[FakeFriend]) -> Result<(), String> {
    std::fs::write(path(), serde_json::to_string_pretty(list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The friends list request: `/epic/friends/v1/<32 hex>` exactly (not the
/// blocklist, requests or suggestions under it).
fn is_friends_list(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/epic/friends/v1/") else { return false };
    valid_id(rest.trim_end_matches('/'))
}

/// Add the fake friends to a friends list reply.
pub fn patch_friends_reply(path: &str, body: &[u8]) -> Option<Vec<u8>> {
    if !is_friends_list(path) {
        return None;
    }
    let fakes = load();
    if fakes.is_empty() {
        return None;
    }
    let mut root: serde_json::Value = serde_json::from_slice(body).ok()?;
    let friends = root.get_mut("friends")?.as_array_mut()?;
    let mut added = 0;
    for f in &fakes {
        let id = f.account_id.to_ascii_lowercase();
        if friends.iter().any(|x| x.get("accountId").and_then(|v| v.as_str()).is_some_and(|a| a.eq_ignore_ascii_case(&id))) {
            continue;
        }
        friends.push(serde_json::json!({ "accountId": id, "created": "2026-01-01T00:00:00.000Z", "favorite": false }));
        added += 1;
    }
    if added == 0 {
        return None;
    }
    crate::applog::event(&format!("fake friends: added {added} to the friends list"));
    serde_json::to_vec(&root).ok()
}

#[tauri::command]
pub fn fake_friends_list() -> Vec<FakeFriend> {
    load()
}

#[tauri::command]
pub fn fake_friends_add(account_id: String, note: String) -> Result<Vec<FakeFriend>, String> {
    let id: String = account_id.trim().chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    if !valid_id(&id) {
        return Err("That isn't an Epic account ID (32 letters and numbers, like 5eec9436f96143ae8d630433425538c1).".into());
    }
    let mut list = load();
    if list.iter().any(|f| f.account_id == id) {
        return Err("That player is already in your fake friends.".into());
    }
    if list.len() >= 100 {
        return Err("You can have up to 100 fake friends.".into());
    }
    list.push(FakeFriend {
        account_id: id,
        note: note.trim().chars().take(40).collect(),
        status: default_status(),
        in_game: false,
        activity: String::new(),
    });
    save(&list)?;
    Ok(list)
}

/// Change how a fake friend shows up: status, in a match or not, activity.
#[tauri::command]
pub fn fake_friends_update(account_id: String, status: String, in_game: bool, activity: String) -> Result<Vec<FakeFriend>, String> {
    if !matches!(status.as_str(), "online" | "away" | "dnd" | "offline") {
        return Err("Unknown status".into());
    }
    let mut list = load();
    let f = list.iter_mut().find(|f| f.account_id == account_id).ok_or("That friend is no longer in the list")?;
    f.status = status;
    f.in_game = in_game;
    f.activity = activity.chars().filter(|c| !c.is_control()).take(80).collect::<String>().trim().to_string();
    save(&list)?;
    Ok(list)
}

#[tauri::command]
pub fn fake_friends_remove(account_id: String) -> Result<Vec<FakeFriend>, String> {
    let mut list = load();
    list.retain(|f| f.account_id != account_id);
    save(&list)?;
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_only_the_friends_list() {
        assert!(is_friends_list("/epic/friends/v1/5eec9436f96143ae8d630433425538c1"));
        assert!(!is_friends_list("/epic/friends/v1/5eec9436f96143ae8d630433425538c1/blocklist"));
        assert!(!is_friends_list("/epic/presence/v1/x"));
    }
}
