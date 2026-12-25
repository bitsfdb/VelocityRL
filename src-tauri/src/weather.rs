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
    Arena { id: "champions", name: "Champions Field", variants: &[("CS_P", "Default"), ("CS_Day_P", "Day"), ("CS_HW_P", "Rivals Arena")] },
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Settings {
    /// arena id -> chosen variant file stem
    #[serde(default)]
    overrides: BTreeMap<String, String>,
}

/// Whole-level swaps made by versions up to 2.5.0 (replaced file stem -> the
/// variant copied over it). Only read now, to put the originals back.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Installed {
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

/// The merges that give each arena its chosen weather. Every other variant of
/// the arena keeps its own level, with its field, boost pads, networked
/// objects and sounds, and takes the chosen variant's scenery. (Copying the
/// chosen variant's whole level over it changed the networked objects the
/// match refers to, which broke boosts, actors, replays and sounds.)
pub fn merges(cooked: &Path) -> Vec<crate::merge::Merge> {
    let ok = crate::merge::mergeable_arenas(cooked);
    let can = |s: &str| ok.iter().any(|a| a.eq_ignore_ascii_case(s));
    wanted(cooked, &read_json(&settings_path()))
        .into_iter()
        .filter(|(core, scenery)| can(core) && can(scenery))
        .map(|(core, scenery)| crate::merge::Merge { core, scenery })
        .collect()
}

/// Put back the arenas that versions up to 2.5.0 replaced with a copy of
/// another variant. Returns what could not be put back.
pub fn migrate_legacy(cooked: &Path) -> Vec<String> {
    let mut installed: Installed = read_json(&installed_path());
    if installed.files.is_empty() {
        return Vec::new();
    }
    let mut errors = Vec::new();
    for target in installed.files.keys().cloned().collect::<Vec<_>>() {
        let bak = backup(cooked, &target);
        let done = if bak.exists() {
            match std::fs::rename(&bak, upk(cooked, &target)) {
                Ok(()) => true,
                Err(e) if e.raw_os_error() == Some(32) => {
                    errors.push(format!("Rocket League has {target} loaded. Close it and try again."));
                    false
                }
                Err(e) => {
                    errors.push(format!("{target}: {e}"));
                    false
                }
            }
        } else {
            true
        };
        if done {
            installed.files.remove(&target);
            mark_swap(&format!("{target}.upk"), None, false);
        }
    }
    let _ = write_json(&installed_path(), &installed);
    if installed.files.is_empty() {
        crate::applog::event("weather: put back the arenas an older version had replaced");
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

/// Tell the integrity check which arena packages VelocityRL replaced (or no
/// longer replaces).
pub fn mark_swap(file: &str, fingerprint: Option<&str>, on: bool) {
    let Some(app) = APP.get() else { return };
    let mut state = crate::load_integrity(app);
    if on {
        crate::integrity::mark_swap_package(&mut state, file, fingerprint);
    } else {
        crate::integrity::clear_swap_package(&mut state, file);
    }
    let _ = crate::save_integrity(app, &state);
}

pub fn init(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
}

/// The arenas follow the vanilla switch through `merge`, which installs and
/// removes the weather merges. Kept for the callers in `vanilla`.
pub fn set_game_dir(_game_dir: &Path) {}
pub fn follow(_active: bool) {}

/// Is this arena file part of a saved weather override?
pub fn overrides_arena(stem: &str) -> bool {
    let settings: Settings = read_json(&settings_path());
    ARENAS.iter().any(|a| {
        settings.overrides.contains_key(a.id) && a.variants.iter().any(|(s, _)| s.eq_ignore_ascii_case(stem))
    })
}

#[derive(Serialize)]
pub struct WeatherArena {
    id: String,
    name: String,
    chosen: Option<String>,
    /// False when this arena can't take another scenery (see `merge`).
    supported: bool,
    variants: Vec<WeatherVariant>,
}

#[derive(Serialize)]
pub struct WeatherVariant {
    stem: String,
    label: String,
    installed: bool,
}

fn arena_supported(a: &Arena, cooked: &Path, ok: &[String]) -> bool {
    a.variants
        .iter()
        .filter(|(s, _)| upk(cooked, s).exists() || backup(cooked, s).exists())
        .all(|(s, _)| ok.iter().any(|x| x.eq_ignore_ascii_case(s)))
}

#[tauri::command]
pub async fn weather_list(app: tauri::AppHandle) -> Result<Vec<WeatherArena>, String> {
    let config = crate::get_config(app).await?;
    let cooked = cooked_dir(&config.game_dir).ok_or("Set your Rocket League folder in Settings first.")?;
    let settings: Settings = read_json(&settings_path());
    let ok = crate::merge::mergeable_arenas(&cooked);
    Ok(ARENAS
        .iter()
        .map(|a| WeatherArena {
            id: a.id.into(),
            name: a.name.into(),
            chosen: settings.overrides.get(a.id).cloned(),
            supported: arena_supported(a, &cooked, &ok),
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
/// apply it now if the proxy is running and the game is closed.
#[tauri::command]
pub async fn weather_set(app: tauri::AppHandle, arena: String, variant: Option<String>) -> Result<Vec<String>, String> {
    let def = ARENAS.iter().find(|a| a.id == arena).ok_or("Unknown arena")?;
    let config = crate::get_config(app).await?;
    let cooked = cooked_dir(&config.game_dir).ok_or("Set your Rocket League folder in Settings first.")?;
    let mut settings: Settings = read_json(&settings_path());
    match variant {
        Some(v) if def.variants.iter().any(|(s, _)| *s == v) => {
            let ok = crate::merge::mergeable_arenas(&cooked);
            if !arena_supported(def, &cooked, &ok) {
                return Err(format!("Weather for {} is not supported yet.", def.name));
            }
            if settings.overrides.get(&arena) != Some(&v) && crate::merge::has_core(&cooked, def.variants.iter().map(|(s, _)| *s)) {
                return Err(format!("{} is part of a merged arena. Remove that merge first.", def.name));
            }
            settings.overrides.insert(arena, v);
        }
        Some(_) => return Err("Unknown weather for this arena".into()),
        None => {
            settings.overrides.remove(&arena);
        }
    }
    write_json(&settings_path(), &settings)?;
    let active = crate::proxy::is_proxy_running();
    tauri::async_runtime::spawn_blocking(move || crate::merge::apply_now(active))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
#[path = "../local_tests/weather/tests.rs"]
mod tests;
