/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Weather override: an arena always loads the weather variant the player
//! picked. Every other variant's main level is replaced by a copy of the picked
//! one (original kept as `<file>.vrl_bak`), carrying the original's package
//! GUID. Overrides are applied while the proxy runs and undone when it stops,
//! like the vanilla switch for the patched script packages.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Arena {
    pub id: &'static str,
    pub name: &'static str,
    /// (main level file stem, weather label)
    pub variants: &'static [(&'static str, &'static str)],
}

pub const ARENAS: &[Arena] = &[
    Arena { id: "stadium", name: "DFH Stadium", variants: &[("Stadium_P", "Default"), ("Stadium_Day_P", "Day"), ("Stadium_Foggy_P", "Stormy"), ("Stadium_Winter_P", "Snowy"), ("Stadium_Race_Day_P", "Circuit"), ("Stadium_10A_P", "10th Anniversary"), ("FNI_Stadium_P", "Night")] },
    Arena { id: "mannfield", name: "Mannfield", variants: &[("EuroStadium_P", "Default"), ("EuroStadium_Night_P", "Night"), ("EuroStadium_Dusk_P", "Dusk"), ("EuroStadium_Rainy_P", "Stormy"), ("EuroStadium_SnowNight_P", "Snowy")] },
    Arena { id: "beckwith", name: "Beckwith Park", variants: &[("Park_P", "Default"), ("Park_Night_P", "Midnight"), ("Park_Rainy_P", "Stormy"), ("Park_Snowy_P", "Snowy"), ("Park_Bman_P", "Gotham Night")] },
    Arena { id: "urban", name: "Urban Central", variants: &[("TrainStation_P", "Default"), ("TrainStation_Night_P", "Night"), ("TrainStation_Dawn_P", "Dawn"), ("Haunted_TrainStation_P", "Haunted")] },
    Arena { id: "utopia", name: "Utopia Coliseum", variants: &[("UtopiaStadium_P", "Default"), ("UtopiaStadium_Dusk_P", "Dusk"), ("UtopiaStadium_Snow_P", "Snowy"), ("UtopiaStadium_Lux_P", "Gilded")] },
    Arena { id: "salty", name: "Salty Shores", variants: &[("Beach_P", "Default"), ("Beach_Night_P", "Night"), ("Beach_Night_GRS_P", "Salty Fest")] },
    Arena { id: "farmstead", name: "Farmstead", variants: &[("Farm_P", "Default"), ("Farm_Night_P", "Night"), ("Farm_HW_P", "Spooky"), ("Farm_GRS_P", "Pitched")] },
    Arena { id: "woods", name: "Drift Woods", variants: &[("Woods_P", "Default"), ("Woods_Night_P", "Night")] },
    Arena { id: "champions", name: "Champions Field", variants: &[("CS_P", "Default"), ("CS_Day_P", "Day"), ("CS_HW_P", "Spooky")] },
    Arena { id: "temple", name: "Forbidden Temple", variants: &[("CHN_Stadium_P", "Default"), ("CHN_Stadium_Day_P", "Day")] },
    Arena { id: "neotokyo", name: "Neo Tokyo", variants: &[("NeoTokyo_Standard_P", "Default"), ("NeoTokyo_Toon_P", "Comic"), ("NeoTokyo_Hax_P", "Hacked"), ("NeoTokyo_Arcade_P", "Arcade")] },
    Arena { id: "aquadome", name: "AquaDome", variants: &[("Underwater_P", "Default"), ("Underwater_GRS_P", "Salty Shallows")] },
    Arena { id: "wasteland_s", name: "Wasteland (Standard)", variants: &[("Wasteland_S_P", "Default"), ("Wasteland_Night_S_P", "Night")] },
    Arena { id: "wasteland", name: "Wasteland", variants: &[("Wasteland_P", "Default"), ("Wasteland_Night_P", "Night"), ("Wasteland_GRS_P", "Pitched")] },
    Arena { id: "starbase", name: "Starbase ARC", variants: &[("ARC_Standard_P", "Default"), ("ARC_Darc_P", "Aftermath")] },
    Arena { id: "futura", name: "Futura Garden", variants: &[("UF_Day_P", "Day"), ("UF_Night_P", "Night")] },
    Arena { id: "deadeye", name: "Deadeye Canyon", variants: &[("Outlaw_P", "Default"), ("Outlaw_Oasis_P", "Oasis")] },
];

const BACKUP_EXT: &str = "vrl_bak";
/// 2: copies are re-encrypted with the target package's key.
const INSTALL_VERSION: u32 = 2;

/// Serializes every apply/restore so two can't interleave on the same files.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Settings {
    /// arena id -> chosen variant file stem
    #[serde(default)]
    overrides: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Installed {
    /// Layout of the copies; older ones are redone.
    #[serde(default)]
    version: u32,
    /// replaced file stem -> variant stem copied over it
    #[serde(default)]
    files: BTreeMap<String, String>,
}

fn settings_path() -> PathBuf {
    crate::psynet::config_dir().join("weather.json")
}
fn installed_path() -> PathBuf {
    crate::psynet::config_dir().join("weather_installed.json")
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
    cooked.join(format!("{stem}.upk.{BACKUP_EXT}"))
}

/// Byte offset of the package GUID in a package's plaintext summary.
fn guid_offset(data: &[u8]) -> Option<usize> {
    if data.len() < 16 || u32::from_le_bytes(data[0..4].try_into().ok()?) != 0x9E2A_83C1 {
        return None;
    }
    let len = i32::from_le_bytes(data[12..16].try_into().ok()?);
    let folder = if len >= 0 { len as usize } else { (-(len as i64)) as usize * 2 };
    let off = 16 + folder + 12 * 4;
    (data.len() >= off + 16).then_some(off)
}

fn package_guid(path: &Path) -> Result<[u8; 16], String> {
    use std::io::Read;
    let mut head = vec![0u8; 4096];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    head.truncate(n);
    let off = guid_offset(&head).ok_or_else(|| format!("{} is not a game package", path.display()))?;
    Ok(head[off..off + 16].try_into().unwrap())
}

fn locked_error(stem: &str, e: &std::io::Error) -> String {
    if e.raw_os_error() == Some(32) {
        format!("Rocket League has {stem} loaded. Go back to the main menu and try again.")
    } else {
        format!("{stem}: {e}")
    }
}

fn source_package_path(cooked: &Path, stem: &str) -> PathBuf {
    if backup(cooked, stem).exists() { backup(cooked, stem) } else { upk(cooked, stem) }
}

/// The source level, re-encrypted with the target package's own key and
/// carrying its GUID: the game decrypts each package with the key for its
/// file name.
fn retarget(original: &Path, source: &Path, target: &str, source_stem: &str) -> Result<Vec<u8>, String> {
    let keys = crate::upk::crypto::load_keys(include_str!("../resources/keys.txt"));
    let orig = std::fs::read(original).map_err(|e| format!("{}: {e}", original.display()))?;
    let orig = crate::upk::package::Package::open(&orig, &keys).map_err(|e| format!("{target}: {e}"))?;
    let src = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let mut pkg = crate::upk::package::Package::open(&src, &keys).map_err(|e| format!("{source_stem}: {e}"))?;
    pkg.set_key(orig.key());
    pkg.set_guid(orig.guid());
    pkg.write().map_err(|e| format!("{target}: {e}"))
}

fn install_one(app: &tauri::AppHandle, cooked: &Path, target: &str, source: &str) -> Result<(), String> {
    let target_path = upk(cooked, target);
    let bak = backup(cooked, target);
    if !bak.exists() {
        if !target_path.exists() {
            return Ok(());
        }
        std::fs::rename(&target_path, &bak).map_err(|e| locked_error(target, &e))?;
    }
    let bytes = retarget(&bak, &source_package_path(cooked, source), target, source)?;
    std::fs::write(&target_path, &bytes).map_err(|e| locked_error(target, &e))?;
    let file = format!("{target}.upk");
    let fp = crate::integrity::upk_fingerprint(&target_path);
    let mut state = crate::load_integrity(app);
    crate::integrity::mark_swap_package(&mut state, &file, fp.as_deref());
    let _ = crate::save_integrity(app, &state);
    Ok(())
}

fn restore_one(app: &tauri::AppHandle, cooked: &Path, target: &str) -> Result<(), String> {
    let bak = backup(cooked, target);
    if bak.exists() {
        let target_path = upk(cooked, target);
        if target_path.exists() {
            std::fs::remove_file(&target_path).map_err(|e| locked_error(target, &e))?;
        }
        std::fs::rename(&bak, &target_path).map_err(|e| locked_error(target, &e))?;
    }
    let mut state = crate::load_integrity(app);
    crate::integrity::clear_swap_package(&mut state, &format!("{target}.upk"));
    let _ = crate::save_integrity(app, &state);
    Ok(())
}

/// target stem -> source stem for the saved choices, limited to files present.
fn wanted(cooked: &Path, settings: &Settings) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for arena in ARENAS {
        let Some(choice) = settings.overrides.get(arena.id) else { continue };
        if !arena.variants.iter().any(|(s, _)| s == choice) {
            continue;
        }
        let present = |s: &str| upk(cooked, s).exists() || backup(cooked, s).exists();
        if !present(choice) {
            continue;
        }
        for (stem, _) in arena.variants {
            if stem != choice && present(stem) {
                out.insert(stem.to_string(), choice.clone());
            }
        }
    }
    out
}

/// Bring the game files in line with `active` (true: saved choices, false: none).
/// Returns the files that could not be changed (e.g. the arena is loaded).
fn sync(app: &tauri::AppHandle, cooked: &Path, active: bool) -> Vec<String> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let want = if active { wanted(cooked, &read_json(&settings_path())) } else { BTreeMap::new() };
    let mut installed: Installed = read_json(&installed_path());
    let mut errors = Vec::new();
    if installed.version != INSTALL_VERSION {
        let old: Vec<String> = installed.files.keys().cloned().collect();
        for target in old {
            match restore_one(app, cooked, &target) {
                Ok(()) => {
                    installed.files.remove(&target);
                }
                Err(e) => errors.push(e),
            }
        }
        if installed.files.is_empty() {
            installed.version = INSTALL_VERSION;
        }
    }
    let stale: Vec<String> = installed
        .files
        .iter()
        .filter(|(t, s)| want.get(*t) != Some(*s))
        .map(|(t, _)| t.clone())
        .collect();
    for target in stale {
        match restore_one(app, cooked, &target) {
            Ok(()) => {
                installed.files.remove(&target);
            }
            Err(e) => errors.push(e),
        }
    }
    for (target, source) in &want {
        if installed.files.get(target) == Some(source) {
            continue;
        }
        match install_one(app, cooked, target, source) {
            Ok(()) => {
                installed.files.insert(target.clone(), source.clone());
            }
            Err(e) => errors.push(e),
        }
    }
    let _ = write_json(&installed_path(), &installed);
    if !errors.is_empty() {
        crate::applog::event(&format!("weather: {}", errors.join("; ")));
    }
    errors
}

fn cooked_dir(game_dir: &str) -> Option<PathBuf> {
    if game_dir.is_empty() {
        return None;
    }
    crate::upk::palette::resolve_cooked_dir(Path::new(game_dir)).ok()
}

static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();
static GAME_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn init(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
}

pub fn set_game_dir(game_dir: &Path) {
    if let Ok(mut d) = GAME_DIR.lock() {
        *d = cooked_dir(&game_dir.to_string_lossy());
    }
}

/// Follow the vanilla switch: overrides on while VelocityRL runs, originals
/// back otherwise. Restoring is a rename and runs inline (also at app exit);
/// installing copies whole levels and runs on its own thread.
pub fn follow(active: bool) {
    let Some(app) = APP.get().cloned() else { return };
    let Some(cooked) = GAME_DIR.lock().ok().and_then(|d| d.clone()) else { return };
    if active {
        std::thread::spawn(move || {
            sync(&app, &cooked, true);
        });
    } else {
        sync(&app, &cooked, false);
    }
}

#[derive(Serialize)]
pub struct WeatherArena {
    id: String,
    name: String,
    chosen: Option<String>,
    variants: Vec<WeatherVariant>,
}

#[derive(Serialize)]
pub struct WeatherVariant {
    stem: String,
    label: String,
    installed: bool,
}

#[tauri::command]
pub async fn weather_list(app: tauri::AppHandle) -> Result<Vec<WeatherArena>, String> {
    let config = crate::get_config(app).await?;
    let cooked = cooked_dir(&config.game_dir).ok_or("Set your Rocket League folder in Settings first.")?;
    let settings: Settings = read_json(&settings_path());
    Ok(ARENAS
        .iter()
        .map(|a| WeatherArena {
            id: a.id.into(),
            name: a.name.into(),
            chosen: settings.overrides.get(a.id).cloned(),
            variants: a
                .variants
                .iter()
                .map(|(stem, label)| WeatherVariant {
                    stem: stem.to_string(),
                    label: label.to_string(),
                    installed: upk(&cooked, stem).exists() || backup(&cooked, stem).exists(),
                })
                .collect(),
        })
        .collect())
}

/// Save the weather for one arena (`variant` None = the game's own choice) and
/// apply it now if the proxy is running.
#[tauri::command]
pub async fn weather_set(app: tauri::AppHandle, arena: String, variant: Option<String>) -> Result<Vec<String>, String> {
    let def = ARENAS.iter().find(|a| a.id == arena).ok_or("Unknown arena")?;
    let mut settings: Settings = read_json(&settings_path());
    match variant {
        Some(v) if def.variants.iter().any(|(s, _)| *s == v) => {
            settings.overrides.insert(arena, v);
        }
        Some(_) => return Err("Unknown weather for this arena".into()),
        None => {
            settings.overrides.remove(&arena);
        }
    }
    write_json(&settings_path(), &settings)?;
    let config = crate::get_config(app.clone()).await?;
    let cooked = cooked_dir(&config.game_dir).ok_or("Set your Rocket League folder in Settings first.")?;
    let active = crate::proxy::is_proxy_running();
    Ok(tauri::async_runtime::spawn_blocking(move || sync(&app, &cooked, active))
        .await
        .map_err(|e| e.to_string())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(folder: &str) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&0x9E2A_83C1u32.to_le_bytes());
        d.extend_from_slice(&[0u8; 8]);
        d.extend_from_slice(&((folder.len() + 1) as i32).to_le_bytes());
        d.extend_from_slice(folder.as_bytes());
        d.push(0);
        d.extend_from_slice(&[0u8; 48]);
        d.extend_from_slice(&[7u8; 16]);
        d.extend_from_slice(&[0u8; 32]);
        d
    }

    #[test]
    fn finds_guid_after_folder_name() {
        let d = summary("None");
        let off = guid_offset(&d).unwrap();
        assert_eq!(&d[off..off + 16], &[7u8; 16]);
    }

    #[test]
    fn rejects_non_packages() {
        assert!(guid_offset(&[0u8; 200]).is_none());
    }

    #[test]
    fn arena_ids_are_unique() {
        let mut ids: Vec<_> = ARENAS.iter().map(|a| a.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ARENAS.len());
    }
}
