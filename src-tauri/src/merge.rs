/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Merged arenas: a scenery arena around a core arena (see `upk::mapmerge`).
//! The core arena's main level is replaced (original kept as `.vrl_bak`) and
//! the scenery package is added next to it. Like the weather override, merges
//! are on while the proxy runs and undone when it stops.
//!
//! The game lists its package files once at startup, so a merge may only be
//! installed or removed while Rocket League is closed: a level that loads a
//! scenery package the game has not listed crashes it. While the game runs,
//! changes wait and are applied as soon as it closes.

use crate::upk::mapmerge;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());
static COOKED: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Merge {
    /// Arena whose field and actors you play in (file stem, e.g. Stadium_P).
    pub core: String,
    /// Arena whose scenery surrounds it.
    pub scenery: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Settings {
    #[serde(default)]
    merges: Vec<Merge>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Installed {
    #[serde(default)]
    merges: Vec<Merge>,
    /// core file stem -> size and modified time of the core we wrote. A different
    /// stamp means the game (an update or a file check) replaced it.
    #[serde(default)]
    stamps: BTreeMap<String, String>,
}

fn settings_path() -> PathBuf {
    crate::psynet::config_dir().join("merges.json")
}
fn installed_path() -> PathBuf {
    crate::psynet::config_dir().join("merges_installed.json")
}
fn read_json<T: Default + for<'de> Deserialize<'de>>(p: &Path) -> T {
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<(), String> {
    std::fs::write(p, serde_json::to_string_pretty(v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn upk(cooked: &Path, stem: &str) -> PathBuf {
    cooked.join(format!("{stem}.upk"))
}
fn backup(cooked: &Path, stem: &str) -> PathBuf {
    cooked.join(format!("{stem}.upk.vrl_bak"))
}
fn scene_name(scenery: &str) -> String {
    format!("vrl_scene_{}", scenery.to_ascii_lowercase())
}
fn scene_path(cooked: &Path, scenery: &str) -> PathBuf {
    cooked.join(format!("{}.upk", scene_name(scenery)))
}

fn old_scene_path(cooked: &Path, scenery: &str) -> PathBuf {
    cooked.join("mods").join(format!("{}.upk", scene_name(scenery)))
}
/// The game's own copy of an arena (its backup while something replaced it).
fn original(cooked: &Path, stem: &str) -> PathBuf {
    if backup(cooked, stem).exists() { backup(cooked, stem) } else { upk(cooked, stem) }
}

fn locked(stem: &str, e: &std::io::Error) -> String {
    if e.raw_os_error() == Some(32) {
        format!("Rocket League has {stem} loaded. Go back to the main menu and try again.")
    } else {
        format!("{stem}: {e}")
    }
}

fn stamp(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(format!("{}:{}", m.len(), t.as_nanos()))
}

/// Written under a temporary name and renamed into place, so the game never
/// finds half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("upk.vrl_tmp");
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Scenery packages built during one sync: arenas that share a scenery (all
/// the weathers of one arena) build and write it once.
#[derive(Default)]
struct Scenes {
    built: HashMap<String, Result<(mapmerge::SceneInfo, bool), String>>,
    written: HashSet<String>,
}

/// Everything that can fail (reading, building, writing) happens before the
/// game's own file is touched, and the new core goes in with a rename, so a
/// failure never leaves an arena missing or half written.
fn install(cooked: &Path, m: &Merge, keys: &[[u8; 32]], scenes: &mut Scenes) -> Result<(), String> {
    let id = m.scenery.to_ascii_lowercase();
    if !scenes.built.contains_key(&id) {
        let built = std::fs::read(original(cooked, &m.scenery))
            .map_err(|e| format!("{}: {e}", m.scenery))
            .and_then(|a| mapmerge::build_scene(&a, keys).map(|s| (s, mapmerge::has_ground(&a, keys))));
        scenes.built.insert(id.clone(), built);
    }
    let (scene, ground) = scenes.built[&id].as_ref().map_err(|e| e.clone())?;
    let b = std::fs::read(original(cooked, &m.core)).map_err(|e| format!("{}: {e}", m.core))?;
    let core = mapmerge::build_core(&b, keys, scene, &scene_name(&m.scenery), *ground)?;
    if !scenes.written.contains(&id) {
        write_atomic(&scene_path(cooked, &m.scenery), &scene.bytes).map_err(|e| locked(&m.scenery, &e))?;
        scenes.written.insert(id);
    }
    let _ = std::fs::remove_file(old_scene_path(cooked, &m.scenery));
    let target = upk(cooked, &m.core);
    let bak = backup(cooked, &m.core);
    let tmp = target.with_extension("upk.vrl_tmp");
    if let Err(e) = std::fs::write(&tmp, &core.bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(locked(&m.core, &e));
    }
    let made_backup = !bak.exists();
    if made_backup {
        if let Err(e) = std::fs::rename(&target, &bak) {
            let _ = std::fs::remove_file(&tmp);
            return Err(locked(&m.core, &e));
        }
    }
    if let Err(e) = std::fs::rename(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        if made_backup {
            let _ = std::fs::rename(&bak, &target);
        }
        return Err(locked(&m.core, &e));
    }
    let fp = crate::integrity::upk_fingerprint(&target);
    crate::weather::mark_swap(&format!("{}.upk", m.core), fp.as_deref(), true);
    crate::applog::event(&format!("merge: {} scenery around {} installed", m.scenery, m.core));
    Ok(())
}

fn remove(cooked: &Path, m: &Merge, still_used: bool) -> Result<(), String> {
    let bak = backup(cooked, &m.core);
    if bak.exists() {
        // replaces our core in one step; the arena file is never missing
        std::fs::rename(&bak, upk(cooked, &m.core)).map_err(|e| locked(&m.core, &e))?;
    }
    crate::weather::mark_swap(&format!("{}.upk", m.core), None, false);
    if !still_used {
        let _ = std::fs::remove_file(scene_path(cooked, &m.scenery));
        let _ = std::fs::remove_file(old_scene_path(cooked, &m.scenery));
    }
    crate::applog::event(&format!("merge: {} restored", m.core));
    Ok(())
}

static WAITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Apply the merges once Rocket League has closed.
fn apply_after_game_closes(cooked: PathBuf, active: bool) {
    if WAITING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        while crate::psynet::rocket_league_running() {
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
        WAITING.store(false, std::sync::atomic::Ordering::SeqCst);
        let active = active && crate::proxy::is_proxy_running();
        sync_with(&cooked, active);
    });
}

/// The merges the user set plus the ones that give each arena its chosen
/// weather (a core arena set by the user is left alone).
fn desired(cooked: &Path, active: bool) -> Vec<Merge> {
    if !active {
        return Vec::new();
    }
    let mut want = read_json::<Settings>(&settings_path()).merges;
    for w in crate::weather::merges(cooked) {
        if !want.iter().any(|m| m.core.eq_ignore_ascii_case(&w.core)) {
            want.push(w);
        }
    }
    want
}

fn same(a: &[Merge], b: &[Merge]) -> bool {
    a.len() == b.len() && a.iter().all(|m| b.contains(m))
}

fn sync_with(cooked: &Path, active: bool) -> Vec<String> {
    if crate::psynet::rocket_league_running() {
        let want = desired(cooked, active);
        let installed: Installed = read_json(&installed_path());
        if same(&want, &installed.merges) {
            return Vec::new();
        }
        apply_after_game_closes(cooked.to_path_buf(), active);
        return vec!["Rocket League is open: the weather and merges apply as soon as you close it.".into()];
    }
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut errors = crate::weather::migrate_legacy(cooked);
    let want = desired(cooked, active);
    let mut installed: Installed = read_json(&installed_path());
    for m in &installed.merges {
        let (new, old) = (scene_path(cooked, &m.scenery), old_scene_path(cooked, &m.scenery));
        if !new.exists() && old.exists() {
            let _ = std::fs::rename(&old, &new);
        }
    }
    // A game update or file check may have replaced a core we installed. The new
    // file is then the real original and our backup is out of date: drop the
    // backup and build again from the new file. Restoring the old backup would
    // put last version's arena back into the game.
    for core in installed.merges.iter().map(|m| m.core.clone()).collect::<Vec<_>>() {
        let now = stamp(&upk(cooked, &core));
        match installed.stamps.get(&core) {
            None => {
                // installed by an older version of the app: adopt what is there
                if let Some(n) = now {
                    installed.stamps.insert(core, n);
                }
            }
            Some(rec) if now.as_ref() == Some(rec) => {}
            Some(_) => {
                if now.is_some() {
                    let _ = std::fs::remove_file(backup(cooked, &core));
                    crate::applog::event(&format!("merge: {core} was replaced by the game; building it again"));
                }
                installed.merges.retain(|m| m.core != core);
                installed.stamps.remove(&core);
            }
        }
    }
    let stale: Vec<Merge> = installed.merges.iter().filter(|m| !want.contains(m)).cloned().collect();
    for m in stale {
        let used = want.iter().any(|w| w.scenery == m.scenery);
        match remove(cooked, &m, used) {
            Ok(()) => {
                installed.merges.retain(|x| *x != m);
                installed.stamps.remove(&m.core);
            }
            Err(e) => errors.push(e),
        }
    }
    let keys = crate::upk::crypto::load_keys(include_str!("../resources/keys.txt"));
    let mut scenes = Scenes::default();
    for m in &want {
        if installed.merges.contains(m) {
            continue;
        }
        // a core that is still merged with another scenery goes back first
        if let Some(old) = installed.merges.iter().find(|x| x.core == m.core).cloned() {
            let used = want.iter().any(|w| w.scenery == old.scenery);
            if let Err(e) = remove(cooked, &old, used) {
                errors.push(e);
                continue;
            }
            installed.merges.retain(|x| x.core != m.core);
            installed.stamps.remove(&m.core);
        }
        match install(cooked, m, &keys, &mut scenes) {
            Ok(()) => {
                installed.merges.push(m.clone());
                if let Some(n) = stamp(&upk(cooked, &m.core)) {
                    installed.stamps.insert(m.core.clone(), n);
                }
                let _ = write_json(&installed_path(), &installed);
            }
            Err(e) => errors.push(format!("{} + {}: {e}", m.core, m.scenery)),
        }
    }
    let _ = write_json(&installed_path(), &installed);
    if !errors.is_empty() {
        crate::applog::event(&format!("merge: {}", errors.join("; ")));
    }
    errors
}

/// Apply the saved merges and weather now (they wait for the game to close).
pub fn apply_now(active: bool) -> Result<Vec<String>, String> {
    let cooked = cooked()?;
    Ok(sync_with(&cooked, active))
}

/// Arenas that can take part in a merge or a weather change.
pub fn mergeable_arenas(cooked: &Path) -> Vec<String> {
    arenas(cooked)
}

/// Is any of these arena files the field of a merge the user set?
pub fn has_core<'a>(_cooked: &Path, stems: impl Iterator<Item = &'a str>) -> bool {
    let merges = read_json::<Settings>(&settings_path()).merges;
    stems.into_iter().any(|s| merges.iter().any(|m| m.core.eq_ignore_ascii_case(s)))
}

pub fn set_game_dir(game_dir: &Path) {
    if let Ok(mut d) = COOKED.lock() {
        *d = crate::upk::palette::resolve_cooked_dir(game_dir).ok();
    }
}

/// Follow the vanilla switch: merges on while VelocityRL runs.
pub fn follow(active: bool) {
    let Some(cooked) = COOKED.lock().ok().and_then(|d| d.clone()) else { return };
    if active {
        std::thread::spawn(move || {
            sync_with(&cooked, true);
        });
    } else {
        sync_with(&cooked, false);
    }
}

fn cooked() -> Result<PathBuf, String> {
    COOKED.lock().ok().and_then(|d| d.clone()).ok_or_else(|| "Set your Rocket League folder in Settings first.".into())
}

#[derive(Serialize)]
pub struct MergeState {
    arenas: Vec<String>,
    merges: Vec<Merge>,
}

/// Arenas with the standard field that can take part in a merge.
fn arenas(cooked: &Path) -> Vec<String> {
    const SKIP: &[&str] = &["labs_", "hoops", "shattershot", "throwbackhockey", "ko_", "menu_", "bg_", "tutorial", "training", "mall_oob", "wasteland_p", "wasteland_night_p", "wasteland_grs", "wasteland_art_p", "wasteland_art_night_p", "arc_p", "neotokyo_p"];
    let mut out: Vec<String> = std::fs::read_dir(cooked)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter_map(|n| n.strip_suffix(".upk").map(str::to_string))
        .filter(|s| s.to_ascii_lowercase().ends_with("_p") && !s.to_ascii_lowercase().starts_with("vrl_"))
        .filter(|s| {
            let l = s.to_ascii_lowercase();
            !SKIP.iter().any(|k| l.starts_with(k) || l == k.trim_end_matches('_'))
        })
        .collect();
    out.sort_by_key(|s| s.to_ascii_lowercase());
    out
}

#[tauri::command]
pub fn merge_list() -> Result<MergeState, String> {
    let cooked = cooked()?;
    Ok(MergeState { arenas: arenas(&cooked), merges: read_json::<Settings>(&settings_path()).merges })
}

/// Save the merges and apply them now if VelocityRL is running.
#[tauri::command]
pub async fn merge_set(merges: Vec<Merge>) -> Result<Vec<String>, String> {
    let cooked = cooked()?;
    if tauri::async_runtime::spawn_blocking(crate::psynet::rocket_league_running).await.unwrap_or(true) {
        return Err("Close Rocket League first: arenas can only be merged or restored while the game is closed.".into());
    }
    let known = arenas(&cooked);
    let mut seen = std::collections::HashSet::new();
    for m in &merges {
        if !known.contains(&m.core) || !known.contains(&m.scenery) {
            return Err("Unknown arena".into());
        }
        if m.core == m.scenery {
            return Err("Pick two different arenas".into());
        }
        if !seen.insert(m.core.to_ascii_lowercase()) {
            return Err(format!("{} is already used as a field", m.core));
        }
        if crate::weather::overrides_arena(&m.core) {
            return Err(format!("{} has a weather override. Set it to Game's choice first.", m.core));
        }
    }
    write_json(&settings_path(), &Settings { merges })?;
    let active = crate::proxy::is_proxy_running();
    tauri::async_runtime::spawn_blocking(move || sync_with(&cooked, active)).await.map_err(|e| e.to_string())
}
