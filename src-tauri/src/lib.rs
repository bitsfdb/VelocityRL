/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::Manager;

mod applog;
mod diag_summary;
#[cfg(windows)]
mod freeze_trace;
mod save_backup;
mod integrity;
mod prepatched;
mod game_file_access;
mod jobobject;
mod network_dump;
mod presets;
mod loadout_wire;
mod clock_image;
mod game_font;
mod sfx;
pub mod psynet;
pub mod upk;
pub mod workshop;
pub mod winprobe;
#[cfg(target_os = "linux")]
pub mod linux_env;
#[cfg(target_os = "linux")]
pub mod linux_sys;
pub mod proxy;
pub mod features;
pub mod savedata;
mod bitpatch;
mod rlim_cfg;
mod presence;
mod spotify;
mod weather;
pub mod boost_file;
mod merge;
mod loadout_code;
mod fake_friends;
mod epic_ws;
mod custom_images;
pub mod vanilla;
mod ads;
pub mod bot_detector;
pub mod udp_proxy;
pub mod avatar;
pub mod plugin_engine;
mod plugin_build;
pub mod plugins;
pub mod marketplace;
mod overlay;
mod presets_file;
mod settings_file;
pub mod proxy_plugins;


#[allow(dead_code)]
pub(crate) fn default_true() -> bool { true }

pub(crate) fn app_config_dir_of(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok()
}

pub(crate) fn now_iso8601_utc() -> String {

    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = d.as_secs();
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);

    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}Z")
}

fn record_swap_history(app: &tauri::AppHandle, kind: &str, entries: &[SwapEntry], note: &str) {
    presets::append_history(app, kind, entries, note);
}

#[derive(Serialize, Deserialize, Clone)]
struct Config {
    game_dir: String,
    #[serde(default)]
    privacy_agreed: bool,
    #[serde(default)]
    privacy_version: String,
    #[serde(default)]
    changelog_on_startup: bool,

    #[serde(default)]
    launch_on_startup: bool,
    #[serde(default)]
    minimize_to_tray: bool,
    #[serde(default = "default_lang")]
    language: String,
}

fn default_lang() -> String {
    "en".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct ItemAttribute {
    #[serde(default, alias = "Key")]
    key: String,
    #[serde(default, alias = "Value")]
    value: serde_json::Value,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct PaintEntry {
    #[serde(default)]
    pub id: i32,
    #[serde(default, alias = "Label", alias = "name", alias = "Name")]
    pub label: String,
}

#[derive(Serialize, Clone, Debug)]
struct Item {
    id: i32,
    product: String,
    image_url: String,
    asset_package: String,
    asset_path: String,
    object_name: Option<String>,
    object_class: Option<String>,
    is_multi_asset_package: Option<bool>,
    package_item_count: Option<usize>,
    compatible_body_id: Option<i64>,
    compatible_body_name: Option<String>,
    slot: String,
    quality: String,
    paintable: Option<bool>,
    paints: Option<Vec<PaintEntry>>,
    attributes: Vec<ItemAttribute>,
    dlc: String,
}

impl<'de> Deserialize<'de> for Item {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let v = serde_json::Value::deserialize(deserializer)?;
        let obj = match v.as_object() {
            Some(o) => o,
            None => return Err(serde::de::Error::custom("Expected object for Item")),
        };

        let get_str = |keys: &[&str]| -> String {
            for &k in keys {
                if let Some(val) = obj.get(k) {
                    if let Some(s) = val.as_str() {
                        return s.to_string();
                    }
                }
            }
            String::new()
        };

        let get_opt_str = |keys: &[&str]| -> Option<String> {
            for &k in keys {
                if let Some(val) = obj.get(k) {
                    if let Some(s) = val.as_str() {
                        return Some(s.to_string());
                    }
                }
            }
            None
        };

        let id = {
            let mut res = 0;
            for &k in &["id", "ID", "id-rl-garage"] {
                if let Some(val) = obj.get(k) {
                    if let Some(n) = val.as_i64() {
                        res = n as i32;
                        break;
                    } else if let Some(s) = val.as_str() {
                        if let Ok(n) = s.trim().parse::<i32>() {
                            res = n;
                            break;
                        }
                    }
                }
            }
            res
        };

        let product = get_str(&["Product", "product", "name", "label", "long_label"]);
        let image_url = get_str(&["src", "thumbnail", "thumbnail_url", "ThumbnailURL", "image_url"]);
        let asset_package = get_str(&["AssetPackage", "asset_package"]);
        let asset_path = get_str(&["AssetPath", "asset_path"]);
        let object_name = get_opt_str(&["ObjectName", "object_name"]);
        let object_class = get_opt_str(&["ObjectClass", "object_class"]);

        let is_multi_asset_package = {
            let mut res = None;
            for &k in &["IsMultiAssetPackage", "is_multi_asset_package"] {
                if let Some(val) = obj.get(k) {
                    if let Some(b) = val.as_bool() {
                        res = Some(b);
                        break;
                    }
                }
            }
            res
        };

        let package_item_count = {
            let mut res = None;
            for &k in &["PackageItemCount", "package_item_count"] {
                if let Some(val) = obj.get(k) {
                    if let Some(n) = val.as_u64() {
                        res = Some(n as usize);
                        break;
                    } else if let Some(s) = val.as_str() {
                        if let Ok(n) = s.trim().parse::<usize>() {
                            res = Some(n);
                            break;
                        }
                    }
                }
            }
            res
        };

        let compatible_body_id = {
            let mut res = None;
            for &k in &["CompatibleBodyId", "compatible_body_id"] {
                if let Some(val) = obj.get(k) {
                    if let Some(n) = val.as_i64() {
                        res = Some(n);
                        break;
                    } else if let Some(s) = val.as_str() {
                        if let Ok(n) = s.trim().parse::<i64>() {
                            res = Some(n);
                            break;
                        }
                    }
                }
            }
            res
        };

        let compatible_body_name = get_opt_str(&["CompatibleBodyName", "compatible_body_name"]);
        let slot = get_str(&["Slot", "slot", "Type", "type"]);
        let quality = get_str(&["Quality", "quality"]);

        let paintable = {
            let mut res = None;
            for &k in &["Paintable", "paintable"] {
                if let Some(val) = obj.get(k) {
                    match val {
                        serde_json::Value::Bool(b) => { res = Some(*b); break; }
                        serde_json::Value::Number(n) => { res = Some(n.as_i64() != Some(0)); break; }
                        serde_json::Value::String(s) => {
                            let s = s.trim().to_lowercase();
                            if matches!(s.as_str(), "true" | "yes" | "1" | "paintable") {
                                res = Some(true); break;
                            } else if matches!(s.as_str(), "false" | "no" | "0" | "unpaintable" | "none") {
                                res = Some(false); break;
                            }
                        }
                        _ => {}
                    }
                }
            }
            res
        };

        let paints: Option<Vec<PaintEntry>> = obj.get("Paints").or_else(|| obj.get("paints"))
            .and_then(|v| serde_json::from_value(v.clone()).ok());

        let attributes: Vec<ItemAttribute> = obj.get("Attributes").or_else(|| obj.get("attributes"))
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();

        let dlc = get_str(&["DLC", "dlc"]);

        Ok(Item {
            id,
            product,
            image_url,
            asset_package,
            asset_path,
            object_name,
            object_class,
            is_multi_asset_package,
            package_item_count,
            compatible_body_id,
            compatible_body_name,
            slot,
            quality,
            paintable,
            paints,
            attributes,
            dlc,
        })
    }
}

pub fn norm_item_slot(slot: &str) -> String {
    slot.to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .collect()
}

pub(crate) fn is_non_swappable(item: &Item) -> bool {
    let pkg = item.asset_package.to_lowercase();

    if pkg == "bots_sf.upk" || pkg.starts_with("bot") || pkg == "tagame.upk" || pkg == "tagame" || pkg.starts_with("tagame") {
        return true;
    }

    if pkg.is_empty() || pkg == "none" {
        return true;
    }
    false
}

#[allow(dead_code)]
fn attr_flag(value: &serde_json::Value) -> Option<bool> {
    match value {
        serde_json::Value::Null => Some(true),
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::Number(n) => Some(n.as_i64() != Some(0)),
        serde_json::Value::String(s) => {
            let s = s.trim().to_lowercase();
            if s.is_empty() {
                Some(true)
            } else if matches!(s.as_str(), "true" | "yes" | "1" | "paintable") {
                Some(true)
            } else if matches!(s.as_str(), "false" | "no" | "0" | "unpaintable" | "none") {
                Some(false)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn item_is_paintable(item: &Item) -> bool {
    if let Some(p) = item.paintable {
        if !p {
            return false;
        }
    }
    if item.id == 12968 {
        return false;
    }
    let slot = item.slot.trim().to_lowercase().replace([' ', '_', '-'], "");
    let unpaintable_slots = [
        "playeranthem", "anthem", "audio", "engineaudio",
        "playertitle", "title",
        "crate", "blueprint", "currency", "drop",
    ];
    if unpaintable_slots.contains(&slot.as_str()) {
        return false;
    }
    true
}


#[derive(Serialize, Deserialize)]
struct BackupFile {
    name: String,
    path: String,
    #[serde(default)]
    image_url: String,
    #[serde(default)]
    swap_from: String,
    #[serde(default)]
    swap_from_paint: String,
    #[serde(default)]
    swap_to: String,
    #[serde(default)]
    swap_to_image: String,
    #[serde(default)]
    slot: String,
    #[serde(default)]
    paint_name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SwapEntry {
    pub owned_id:  i32,
    pub wanted_id: i32,
    #[serde(default)]
    pub owned_name:  String,
    #[serde(default)]
    pub wanted_name: String,
    #[serde(default)]
    pub owned_paint_id: Option<i32>,
    #[serde(default)]
    pub owned_custom_hex: Option<String>,
    #[serde(default)]
    pub paint_id: i32,
    #[serde(default)]
    pub custom_paint_hex: Option<String>,
    #[serde(default)]
    pub asset_package: String,
    #[serde(default)]
    pub slot: Option<String>,
    #[serde(default)]
    pub timestamp: Option<String>, // ISO 8601 UTC e.g. "2026-09-30T00:00:00Z"
}

static ITEMS_CACHE: std::sync::RwLock<Option<std::collections::HashMap<u32, Vec<Item>>>> = std::sync::RwLock::new(None);

pub fn rl_lang_id(lang: &str) -> u32 {
    match lang.trim().to_lowercase().as_str() {
        "de" | "deu" | "german" => 1,
        "nl" | "dut" | "dutch" | "nederlands" => 2,
        "es" | "esn" | "spanish" | "espanol" | "español" => 3,
        "fr" | "fra" | "french" | "francais" | "français" => 4,
        "it" | "ita" | "italian" | "italiano" => 5,
        "ja" | "jpn" | "japanese" => 6,
        "ko" | "kor" | "korean" => 7,
        "pl" | "pol" | "polish" | "polski" => 8,
        "pt" | "ptb" | "portuguese" | "portugues" | "português" => 9,
        "ru" | "rus" | "russian" => 10,
        "tr" | "trk" | "turkish" | "turkce" | "türkçe" => 11,
        _ => 0, // "INT" / "en" / English default
    }
}

pub fn items_api_url_for_lang(lang_id: u32) -> String {
    if lang_id == 0 {
        "https://api.velocityrl.tech/items.json".to_string()
    } else {
        format!("https://api.velocityrl.tech/items.json?l={lang_id}")
    }
}

fn get_cached_items(lang_id: u32) -> Option<Vec<Item>> {
    ITEMS_CACHE.read().ok().and_then(|guard| {
        guard.as_ref().and_then(|map| map.get(&lang_id).cloned())
    })
}

fn set_cached_items(lang_id: u32, items: Vec<Item>) {
    if let Ok(mut guard) = ITEMS_CACHE.write() {
        let map = guard.get_or_insert_with(std::collections::HashMap::new);
        map.insert(lang_id, items);
    }
}

const DIAGNOSTIC_URL: Option<&str> = option_env!("DIAGNOSTIC_URL");
const DIAGNOSTIC_SECRET: Option<&str> = option_env!("DIAGNOSTIC_SECRET");

async fn send_diagnostic(mut payload: serde_json::Value) {
    let (Some(url), Some(secret)) = (DIAGNOSTIC_URL, DIAGNOSTIC_SECRET) else { return };
    if let Some(obj) = payload.as_object_mut() {
        obj.entry("version").or_insert_with(|| json!(env!("CARGO_PKG_VERSION")));
        obj.entry("os").or_insert_with(|| json!(std::env::consts::OS));
        obj.entry("arch").or_insert_with(|| json!(std::env::consts::ARCH));
        obj.entry("timestamp").or_insert_with(|| {
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            json!(ts)
        });
    }
    let client = reqwest::Client::builder()
        .user_agent(app_user_agent())
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap_or_default();
    let _ = client
        .post(url)
        .header("Authorization", format!("Bearer {}", secret))
        .json(&payload)
        .send()
        .await;
}

fn populate_thumbnails(items: &mut [Item]) {
    const THUMB_BASE: &str = "https://api.velocityrl.tech/thumbnails/";
    for item in items.iter_mut() {
        if item.image_url.is_empty() {
            let stem = if item.is_multi_asset_package.unwrap_or(false) && item.object_name.as_ref().map_or(false, |s| !s.is_empty()) {
                item.object_name.as_ref().unwrap()
                    .to_lowercase()
                    .replace("_sf.upk", "")
                    .replace(".upk", "")
            } else if !item.asset_package.is_empty() {
                item.asset_package
                    .to_lowercase()
                    .replace("_sf.upk", "")
                    .replace(".upk", "")
            } else if let Some(ref obj) = item.object_name {
                obj.to_lowercase()
                    .replace("_sf.upk", "")
                    .replace(".upk", "")
            } else {
                continue;
            };
            item.image_url = format!("{}{}_t.png", THUMB_BASE, stem);
        } else if !item.image_url.starts_with("http://") && !item.image_url.starts_with("https://") && !item.image_url.starts_with("/") {
            // Relative filename slug e.g. "skin_octane_dragon_t.png"
            item.image_url = format!("{}{}", THUMB_BASE, item.image_url);
        }
    }
}

pub(crate) fn app_user_agent() -> String {
    format!(
        "VelocityRL/{} ({}; {})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
struct CatalogMetadata {
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    last_modified: Option<String>,
}

fn read_catalog_meta(dir: &Path, lang_id: u32) -> CatalogMetadata {
    let filename = if lang_id == 0 {
        "items.meta.json".to_string()
    } else {
        format!("items_{lang_id}.meta.json")
    };
    let path = dir.join(&filename);
    if let Ok(bytes) = fs::read(&path) {
        if let Ok(meta) = serde_json::from_slice::<CatalogMetadata>(&bytes) {
            return meta;
        }
    }
    if lang_id == 0 {
        let ver_path = dir.join("items.ver");
        if let Ok(ver) = fs::read_to_string(&ver_path) {
            let v = ver.trim();
            if !v.is_empty() {
                return CatalogMetadata {
                    etag: Some(v.to_string()),
                    last_modified: None,
                };
            }
        }
    }
    CatalogMetadata::default()
}

fn write_catalog_meta(dir: &Path, meta: &CatalogMetadata, lang_id: u32) {
    let filename = if lang_id == 0 {
        "items.meta.json".to_string()
    } else {
        format!("items_{lang_id}.meta.json")
    };
    let path = dir.join(&filename);
    if let Ok(data) = serde_json::to_vec(meta) {
        let _ = fs::write(&path, data);
    }
    if lang_id == 0 {
        if let Some(etag) = &meta.etag {
            let _ = fs::write(dir.join("items.ver"), etag);
        }
    }
}

fn get_catalog_dirs(app: &tauri::AppHandle) -> (PathBuf, Option<PathBuf>) {
    let data_dir = app
        .path()
        .app_data_dir()
        .or_else(|_| app.path().app_config_dir())
        .unwrap_or_else(|_| PathBuf::from("."));
    let config_dir = app.path().app_config_dir().ok();
    (data_dir, config_dir)
}

#[allow(dead_code)]
fn load_raw_items_json(app: &tauri::AppHandle) -> Result<String, String> {
    let (data_dir, config_dir) = get_catalog_dirs(app);
    let mut candidates = Vec::new();

    if let Ok(cfg_content) = fs::read_to_string(config_dir.as_ref().unwrap_or(&data_dir).join("config.json")) {
        if let Ok(cfg) = serde_json::from_str::<Config>(&cfg_content) {
            let lid = rl_lang_id(&cfg.language);
            if lid != 0 {
                candidates.push(data_dir.join(format!("items_{lid}.json")));
                if let Some(ref cfg_d) = config_dir {
                    candidates.push(cfg_d.join(format!("items_{lid}.json")));
                }
            }
        }
    }

    candidates.push(data_dir.join("items.json"));
    if let Some(cfg) = config_dir {
        candidates.push(cfg.join("items.json"));
    }
    for p in candidates {
        if p.is_file() {
            if let Ok(s) = fs::read_to_string(&p) {
                return Ok(s);
            }
        }
    }
    Err("Items database missing — check your internet connection and try again.".to_string())
}

async fn parse_items_slice(bytes: Vec<u8>) -> Result<Vec<Item>, String> {
    tokio::task::spawn_blocking(move || {
        let root: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("JSON parse error: {e}"))?;

        let array_val = if let Some(items) = root.get("items").or_else(|| root.get("Items")) {
            items.as_array().ok_or("Items field is not an array")?
        } else if let Some(arr) = root.as_array() {
            arr
        } else {
            return Err("JSON has no items array".to_string());
        };

        let mut items: Vec<Item> = array_val
            .iter()
            .filter_map(|val| serde_json::from_value(val.clone()).ok())
            .collect();

        if items.is_empty() && !array_val.is_empty() {
            return Err("Failed to parse items from JSON array".to_string());
        }

        populate_thumbnails(&mut items);
        Ok(items)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

async fn persist_catalog(
    items: Vec<Item>,
    data_dir: PathBuf,
    config_dir: Option<PathBuf>,
    meta: Option<CatalogMetadata>,
    lang_id: u32,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let _ = fs::create_dir_all(&data_dir);
        let serialized = serde_json::to_vec(&serde_json::json!({ "Items": items }))
            .map_err(|e| format!("JSON serialize error: {e}"))?;

        let file_name = if lang_id == 0 {
            "items.json".to_string()
        } else {
            format!("items_{lang_id}.json")
        };

        let primary_path = data_dir.join(&file_name);
        fs::write(&primary_path, &serialized)
            .map_err(|e| format!("Failed to write {}: {e}", primary_path.display()))?;

        if let Some(ref cfg) = config_dir {
            if cfg != &data_dir {
                let _ = fs::create_dir_all(cfg);
                let _ = fs::write(cfg.join(&file_name), &serialized);
            }
        }

        if let Some(meta) = meta {
            write_catalog_meta(&data_dir, &meta, lang_id);
            if let Some(ref cfg) = config_dir {
                if cfg != &data_dir {
                    write_catalog_meta(cfg, &meta, lang_id);
                }
            }
        }

        Ok(())
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

async fn fetch_catalog_update(
    client: &reqwest::Client,
    url: &str,
    meta: &CatalogMetadata,
) -> Result<Option<(Vec<u8>, CatalogMetadata)>, String> {
    let mut req = client.get(url);
    if let Some(etag) = &meta.etag {
        req = req.header(reqwest::header::IF_NONE_MATCH, etag.as_str());
    }
    if let Some(lm) = &meta.last_modified {
        req = req.header(reqwest::header::IF_MODIFIED_SINCE, lm.as_str());
    }

    let resp = req.send().await.map_err(|e| e.to_string())?;

    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        log::info!("Catalog at {url} is not modified (HTTP 304), retaining cached version");
        return Ok(None);
    }

    if !resp.status().is_success() {
        return Err(format!("HTTP {} from {}", resp.status(), url));
    }

    let new_etag = resp
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let new_lm = resp
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(String::from);

    let bytes = resp.bytes().await.map_err(|e| e.to_string())?.to_vec();

    Ok(Some((
        bytes,
        CatalogMetadata {
            etag: new_etag.or_else(|| meta.etag.clone()),
            last_modified: new_lm.or_else(|| meta.last_modified.clone()),
        },
    )))
}

async fn background_check_items_update(app: tauri::AppHandle, data_dir: PathBuf, config_dir: Option<PathBuf>, lang_id: u32) {
    let client = match reqwest::Client::builder()
        .user_agent(app_user_agent())
        .timeout(std::time::Duration::from_secs(6))
        .build()
    {
        Ok(c) => c,
        Err(_) => return,
    };

    let meta = read_catalog_meta(&data_dir, lang_id);
    let api_url = items_api_url_for_lang(lang_id);
    let github_url = "https://raw.githubusercontent.com/CrunchyRL/RLUPKTools/refs/heads/main/items.json";

    let result = match fetch_catalog_update(&client, &api_url, &meta).await {
        Ok(res) => Ok(res),
        Err(e) => {
            log::warn!("Primary catalog update check failed for lang {lang_id} ({e}), trying fallback");
            if lang_id == 0 {
                fetch_catalog_update(&client, github_url, &meta).await
            } else {
                Err(e)
            }
        }
    };

    match result {
        Ok(None) => {
        }
        Ok(Some((bytes, new_meta))) => {
            if let Ok(items) = parse_items_slice(bytes).await {
                // The server sends no version header, so compare the lists: the
                // window loaded the old one and only reloads when told to.
                let changed = get_cached_items(lang_id).is_none_or(|old| {
                    serde_json::to_vec(&old).ok() != serde_json::to_vec(&items).ok()
                });
                set_cached_items(lang_id, items.clone());
                let _ = persist_catalog(items, data_dir, config_dir, Some(new_meta), lang_id).await;
                if changed {
                    use tauri::Emitter;
                    let _ = app.emit("catalog-updated", ());
                }
            }
        }
        Err(e) => {
            log::warn!("Catalog update check failed for lang {lang_id}: {e}");
        }
    }
}

#[tauri::command]
async fn get_items(app: tauri::AppHandle, lang: Option<String>) -> Result<Vec<Item>, String> {
    let effective_lang = if let Some(l) = lang {
        l
    } else if let Ok(cfg) = get_config(app.clone()).await {
        cfg.language
    } else {
        "en".to_string()
    };

    let lang_id = rl_lang_id(&effective_lang);

    if let Some(cached) = get_cached_items(lang_id) {
        return Ok(cached);
    }

    let (data_dir, config_dir) = get_catalog_dirs(&app);
    let file_name = if lang_id == 0 {
        "items.json".to_string()
    } else {
        format!("items_{lang_id}.json")
    };

    let cache_path = data_dir.join(&file_name);

    let candidate_cache = if cache_path.is_file() {
        Some(cache_path.clone())
    } else if let Some(ref cfg) = config_dir {
        let cfg_path = cfg.join(&file_name);
        if cfg_path.is_file() {
            Some(cfg_path)
        } else {
            None
        }
    } else {
        None
    };

    if let Some(local_path) = candidate_cache {
        if let Ok(bytes) = fs::read(&local_path) {
            if let Ok(items) = parse_items_slice(bytes).await {
                set_cached_items(lang_id, items.clone());

                let d_dir = data_dir.clone();
                let c_dir = config_dir.clone();
                let app_for_update = app.clone();
                tauri::async_runtime::spawn(async move {
                    background_check_items_update(app_for_update, d_dir, c_dir, lang_id).await;
                });

                return Ok(items);
            }
        }
    }

    if lang_id == 0 {
        const BUNDLED_ITEMS_JSON: &str = include_str!("../../resources/items.json");
        if let Ok(items) = parse_items_slice(BUNDLED_ITEMS_JSON.as_bytes().to_vec()).await {
            set_cached_items(lang_id, items.clone());

            let d_dir = data_dir.clone();
            let c_dir = config_dir.clone();
            let items_for_save = items.clone();
            let app_for_update = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = persist_catalog(items_for_save, d_dir.clone(), c_dir.clone(), None, lang_id).await;
                background_check_items_update(app_for_update, d_dir, c_dir, lang_id).await;
            });

            return Ok(items);
        }

        let mut bundled_candidates = Vec::new();
        if let Ok(res_dir) = app.path().resource_dir() {
            bundled_candidates.push(res_dir.join("items.json"));
            bundled_candidates.push(res_dir.join("resources").join("items.json"));
        }
        bundled_candidates.push(PathBuf::from("resources").join("items.json"));

        for bundled in bundled_candidates {
            if bundled.is_file() {
                if let Ok(bytes) = fs::read(&bundled) {
                    if let Ok(items) = parse_items_slice(bytes).await {
                        set_cached_items(lang_id, items.clone());

                        let d_dir = data_dir.clone();
                        let c_dir = config_dir.clone();
                        let items_for_save = items.clone();
                        let app_for_update = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = persist_catalog(items_for_save, d_dir.clone(), c_dir.clone(), None, lang_id).await;
                            background_check_items_update(app_for_update, d_dir, c_dir, lang_id).await;
                        });

                        return Ok(items);
                    }
                }
            }
        }
    }

    let client = reqwest::Client::builder()
        .user_agent(app_user_agent())
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .map_err(|e| e.to_string())?;

    let api_url = items_api_url_for_lang(lang_id);
    let github_url = "https://raw.githubusercontent.com/CrunchyRL/RLUPKTools/refs/heads/main/items.json";

    let empty_meta = CatalogMetadata::default();
    let fetch_res = match fetch_catalog_update(&client, &api_url, &empty_meta).await {
        Ok(Some(res)) => Some(res),
        _ => {
            if lang_id == 0 {
                fetch_catalog_update(&client, github_url, &empty_meta).await.ok().flatten()
            } else {
                fetch_catalog_update(&client, "https://api.velocityrl.tech/items.json", &empty_meta).await.ok().flatten()
            }
        }
    };

    if let Some((bytes, meta)) = fetch_res {
        let items = parse_items_slice(bytes).await?;
        set_cached_items(lang_id, items.clone());

        let d_dir = data_dir.clone();
        let c_dir = config_dir.clone();
        let items_for_save = items.clone();
        tauri::async_runtime::spawn(async move {
            let _ = persist_catalog(items_for_save, d_dir, c_dir, Some(meta), lang_id).await;
        });

        return Ok(items);
    }

    if lang_id != 0 {
        if let Some(cached) = get_cached_items(0) {
            return Ok(cached);
        }
        let fallback_en = data_dir.join("items.json");
        if fallback_en.is_file() {
            if let Ok(bytes) = fs::read(&fallback_en) {
                if let Ok(items) = parse_items_slice(bytes).await {
                    return Ok(items);
                }
            }
        }
    }

    Err("Failed to load items database".into())
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
struct CacheMeta {
    #[serde(default)]
    last_cleared_version: String,
    #[serde(default)]
    last_cleared_build: i64,
    #[serde(default)]
    last_cleared_timestamp: u64,
}

fn read_cache_meta(config_dir: &Path) -> CacheMeta {
    let path = config_dir.join("cache_meta.json");
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(meta) = serde_json::from_str::<CacheMeta>(&content) {
            return meta;
        }
    }
    CacheMeta::default()
}

fn write_cache_meta(config_dir: &Path, meta: &CacheMeta) {
    let path = config_dir.join("cache_meta.json");
    if let Ok(s) = serde_json::to_string_pretty(meta) {
        let _ = fs::write(path, s);
    }
}

fn get_ebwebview_cache_dirs(app: &tauri::AppHandle) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(p) = app.path().app_local_data_dir() {
        roots.push(p.join("EBWebView"));
    }
    if let Ok(p) = app.path().app_data_dir() {
        roots.push(p.join("EBWebView"));
    }
    if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
        roots.push(PathBuf::from(local_appdata).join("com.velocityrl.app").join("EBWebView"));
    }
    roots.sort();
    roots.dedup();

    let mut cache_targets = Vec::new();
    for root in roots {
        if root.exists() {
            cache_targets.push(root.join("Default").join("Cache"));
            cache_targets.push(root.join("Default").join("Code Cache"));
            cache_targets.push(root.join("Default").join("GPUCache"));
            cache_targets.push(root.join("GrShaderCache"));
            cache_targets.push(root.join("ShaderCache"));
            cache_targets.push(root.join("GPUPersistentCache"));
        }
    }
    cache_targets
}

fn remove_dir_contents_best_effort(path: &Path) {
    if !path.exists() {
        return;
    }
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let _ = fs::remove_dir_all(&p);
            } else {
                let _ = fs::remove_file(&p);
            }
        }
    }
    let _ = fs::remove_dir(path);
}

fn clear_webview_cache(app: &tauri::AppHandle) {
    let targets = get_ebwebview_cache_dirs(app);
    let mut cleared_count = 0;
    for dir in targets {
        if dir.exists() {
            if fs::remove_dir_all(&dir).is_ok() {
                cleared_count += 1;
            } else {
                remove_dir_contents_best_effort(&dir);
                cleared_count += 1;
            }
        }
    }
    if cleared_count > 0 {
        applog::event(&format!("clear_webview_cache: cleared {cleared_count} cache directories"));
    }
}

fn purge_api_catalog_files(data_dir: &Path, config_dir: Option<&Path>) {
    let clean_dir = |d: &Path| {
        if let Ok(entries) = fs::read_dir(d) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("items") && (name.ends_with(".json") || name.ends_with(".ver")) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    };
    clean_dir(data_dir);
    if let Some(cfg) = config_dir {
        if cfg != data_dir {
            clean_dir(cfg);
        }
    }
    if let Ok(mut guard) = ITEMS_CACHE.write() {
        *guard = None;
    }
}

fn perform_startup_cache_maintenance(app: &tauri::AppHandle) {
    let (data_dir, config_dir) = get_catalog_dirs(app);
    let cfg_dir = config_dir.as_ref().unwrap_or(&data_dir);
    let meta = read_cache_meta(cfg_dir);

    let current_ver = env!("CARGO_PKG_VERSION");
    let current_build = features::get_client_build_id();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let features = features::get_cached_features();
    let ttl = features.cache.items_ttl_seconds;

    let version_changed = meta.last_cleared_version != current_ver || meta.last_cleared_build != current_build;
    let ttl_expired = meta.last_cleared_timestamp == 0 || now.saturating_sub(meta.last_cleared_timestamp) >= ttl;

    if version_changed || ttl_expired {
        applog::event(&format!(
            "cache maintenance: purging cache (version_changed={version_changed}, ttl_expired={ttl_expired})"
        ));
        clear_webview_cache(app);
        purge_api_catalog_files(&data_dir, config_dir.as_deref());

        let new_meta = CacheMeta {
            last_cleared_version: current_ver.to_string(),
            last_cleared_build: current_build,
            last_cleared_timestamp: now,
        };
        write_cache_meta(cfg_dir, &new_meta);
    }
}

fn catalog_age_seconds(data_dir: &Path, lang_id: u32) -> Option<u64> {
    let file_name = if lang_id == 0 { "items.json".to_string() } else { format!("items_{lang_id}.json") };
    let path = data_dir.join(file_name);
    let meta = fs::metadata(&path).ok()?;
    let modified = meta.modified().ok()?;
    let age = std::time::SystemTime::now().duration_since(modified).ok()?;
    Some(age.as_secs())
}

#[tauri::command]
async fn force_refresh_catalog(app: tauri::AppHandle) -> Result<String, String> {
    let config = get_config(app.clone()).await.unwrap_or_else(|_| Config { game_dir: String::new(), privacy_agreed: false, privacy_version: String::new(), changelog_on_startup: true, launch_on_startup: false, minimize_to_tray: false, language: "en".to_string() });
    let lang_id = rl_lang_id(&config.language);

    let (data_dir, config_dir) = get_catalog_dirs(&app);
    purge_api_catalog_files(&data_dir, config_dir.as_deref());

    let client = reqwest::Client::builder()
        .user_agent(app_user_agent())
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    let api_url = items_api_url_for_lang(lang_id);
    let github_url = "https://raw.githubusercontent.com/CrunchyRL/RLUPKTools/refs/heads/main/items.json";
    let empty_meta = CatalogMetadata::default();

    let fetch_res = match fetch_catalog_update(&client, &api_url, &empty_meta).await {
        Ok(Some(res)) => Some(res),
        _ => fetch_catalog_update(&client, github_url, &empty_meta).await.ok().flatten(),
    };

    let cfg_dir = config_dir.as_ref().unwrap_or(&data_dir);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let new_meta = CacheMeta {
        last_cleared_version: env!("CARGO_PKG_VERSION").to_string(),
        last_cleared_build: features::get_client_build_id(),
        last_cleared_timestamp: now,
    };
    write_cache_meta(cfg_dir, &new_meta);

    if let Some((bytes, meta)) = fetch_res {
        let count = bytes.len();
        let items = parse_items_slice(bytes).await?;
        let item_count = items.len();
        set_cached_items(lang_id, items.clone());
        let _ = persist_catalog(items, data_dir, config_dir, Some(meta), lang_id).await;
        applog::event(&format!("force_refresh_catalog: fetched {item_count} items ({count} bytes)"));
        return Ok(format!("Refreshed — {item_count} items downloaded."));
    }

    Err("Failed to refresh item catalogue — check your internet connection.".into())
}

async fn maybe_refresh_catalog_by_ttl(app: tauri::AppHandle) {
    let (data_dir, config_dir) = get_catalog_dirs(&app);
    let cfg_dir = config_dir.as_ref().unwrap_or(&data_dir);
    let meta = read_cache_meta(cfg_dir);
    let features = features::get_cached_features();
    let ttl = features.cache.items_ttl_seconds;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let should_refresh = if meta.last_cleared_timestamp == 0 {
        let config = get_config(app.clone()).await.unwrap_or_else(|_| Config { game_dir: String::new(), privacy_agreed: false, privacy_version: String::new(), changelog_on_startup: true, launch_on_startup: false, minimize_to_tray: false, language: "en".to_string() });
        let lang_id = rl_lang_id(&config.language);
        catalog_age_seconds(&data_dir, lang_id).map(|age| age >= ttl).unwrap_or(false)
    } else {
        now.saturating_sub(meta.last_cleared_timestamp) >= ttl
    };

    if should_refresh {
        applog::event(&format!("catalog TTL expired (ttl={ttl}s) — force refreshing"));
        use tauri::Emitter;
        if force_refresh_catalog(app.clone()).await.is_ok() {
            let _ = app.emit("catalog-updated", ());
        }
    }
}


#[tauri::command]
async fn get_config(app: tauri::AppHandle) -> Result<Config, String> {
    let config_path = app.path().app_config_dir().map_err(|e| e.to_string())?.join("config.json");
    if config_path.exists() {
        let content = fs::read_to_string(config_path).map_err(|e| e.to_string())?;
        let config: Config = serde_json::from_str(&content).map_err(|e| e.to_string())?;
        Ok(config)
    } else {
        Ok(Config {
            game_dir: "".to_string(),
            privacy_agreed: false,
            privacy_version: "".to_string(),
            changelog_on_startup: true,
            launch_on_startup: false,
            minimize_to_tray: false,
            language: "en".to_string(),
        })
    }
}

#[cfg(windows)]
const STARTUP_TASK_NAME: &str = "VelocityRL";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[cfg(windows)]
fn set_registry_startup(enable: bool, exe_path: &Path) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS, KEY_SET_VALUE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run_key = hkcu.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        KEY_SET_VALUE | KEY_ALL_ACCESS,
    ).or_else(|_| {
        hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .map(|(k, _)| k)
    }).map_err(|e| format!("Failed to open registry Run key: {e}"))?;

    if enable {
        let value = format!("\"{}\"", exe_path.display());
        run_key.set_value("VelocityRL", &value)
            .map_err(|e| format!("Failed to write registry Run key: {e}"))?;
    } else {
        let _ = run_key.delete_value("VelocityRL");
    }
    Ok(())
}

#[cfg(windows)]
fn registry_startup_exists() -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(run_key) = hkcu.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        KEY_READ,
    ) {
        run_key.get_value::<String, _>("VelocityRL").is_ok()
    } else {
        false
    }
}

#[cfg(windows)]
fn scheduled_task_exists() -> bool {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("schtasks");
    cmd.args(["/Query", "/TN", STARTUP_TASK_NAME])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

#[cfg(windows)]
fn create_scheduled_task(exe_path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe_str = format!("\"{}\"", exe_path.display());
    let mut cmd = std::process::Command::new("schtasks");
    cmd.args([
        "/Create",
        "/TN", STARTUP_TASK_NAME,
        "/TR", &exe_str,
        "/SC", "ONLOGON",
        "/RL", "HIGHEST",
        "/F",
    ]);
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "Failed to create scheduled task: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn delete_scheduled_task() {
    use std::os::windows::process::CommandExt;
    if scheduled_task_exists() {
        let mut cmd = std::process::Command::new("schtasks");
        cmd.args(["/Delete", "/TN", STARTUP_TASK_NAME, "/F"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.output();
    }
}

#[cfg(windows)]
fn windows_startup_exists() -> bool {
    registry_startup_exists() || scheduled_task_exists()
}

#[tauri::command]
async fn get_launch_on_startup(app: tauri::AppHandle) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let exists = windows_startup_exists();
        if !exists {
            if let Ok(cfg) = get_config(app).await {
                if cfg.launch_on_startup {
                    return Ok(true);
                }
            }
        }
        Ok(exists)
    }
    #[cfg(target_os = "linux")]
    {
        if crate::linux_env::config_home()
            .map(|c| c.join("autostart/velocityrl.desktop").exists())
            .unwrap_or(false)
        {
            return Ok(true);
        }
        if let Ok(cfg) = get_config(app).await {
            if cfg.launch_on_startup {
                return Ok(true);
            }
        }
        Ok(false)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Ok(false)
    }
}

#[tauri::command]
async fn set_launch_on_startup(app: tauri::AppHandle, enable: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if enable {
            let reg_res = set_registry_startup(true, &exe);
            let task_res = if crate::winprobe::is_elevated() {
                create_scheduled_task(&exe)
            } else {
                create_scheduled_task(&exe).or_else(|_| Ok(()))
            };

            if let Err(ref e) = reg_res {
                if let Err(ref te) = task_res {
                    return Err(format!("Could not register startup: {e} / {te}"));
                }
            }
        } else {
            let _ = set_registry_startup(false, &exe);
            delete_scheduled_task();
        }
    }
    #[cfg(target_os = "linux")]
    {
        let autostart_dir = crate::linux_env::config_home()
            .ok_or("cannot find your configuration folder")?
            .join("autostart");
        let desktop_file = autostart_dir.join("velocityrl.desktop");

        if enable {
            // An AppImage's own mount point disappears when it exits; its file stays.
            let exe = std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .filter(|p| p.is_file())
                .map(Ok)
                .unwrap_or_else(std::env::current_exe)
                .map_err(|e| e.to_string())?;
            // Desktop Entry quoting: backslash-escape the characters special inside quotes.
            let quoted: String = exe
                .to_string_lossy()
                .chars()
                .flat_map(|c| match c {
                    '"' | '`' | '$' | '\\' => vec!['\\', c],
                    other => vec![other],
                })
                .collect();
            std::fs::create_dir_all(&autostart_dir).map_err(|e| e.to_string())?;
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=VelocityRL\nExec=\"{quoted}\"\nHidden=false\nNoDisplay=false\nX-GNOME-Autostart-enabled=true\nTerminal=false\nCategories=Game;Utility;\n"
            );
            std::fs::write(&desktop_file, content).map_err(|e| e.to_string())?;
        } else if desktop_file.exists() {
            let _ = std::fs::remove_file(&desktop_file);
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        return Err("Startup configuration not supported on this platform".into());
    }

    // Persist launch_on_startup setting into config.json
    if let Ok(mut cfg) = get_config(app.clone()).await {
        cfg.launch_on_startup = enable;
        let _ = save_config(app, cfg).await;
    }

    Ok(())
}

fn normalize_game_dir(game_dir: &str) -> String {
    if game_dir.is_empty() {
        return String::new();
    }
    upk::palette::resolve_cooked_dir(Path::new(game_dir))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| game_dir.to_string())
}

#[tauri::command]
async fn save_config(app: tauri::AppHandle, mut config: Config) -> Result<String, String> {
    config.game_dir = normalize_game_dir(&config.game_dir);
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&config_dir).map_err(|e| e.to_string())?;
    let config_path = config_dir.join("config.json");
    let content = serde_json::to_string(&config).map_err(|e| e.to_string())?;
    fs::write(config_path, content).map_err(|e| e.to_string())?;
    if !config.game_dir.is_empty() {
        vanilla::set_game_dir(Path::new(&config.game_dir));
        vanilla::write(crate::proxy::is_proxy_running());
    }
    Ok(config.game_dir)
}

#[tauri::command]
async fn get_backups(app: tauri::AppHandle) -> Result<Vec<BackupFile>, String> {
    let config = get_config(app.clone()).await?;
    let mut backups = Vec::new();
    let title_ids = tauri::async_runtime::spawn_blocking(crate::proxy::get_all_title_ids)
        .await
        .unwrap_or_default();
    if config.game_dir.is_empty() {
        push_title_backups(&mut backups, title_ids);
        return Ok(backups);
    }

    let items = get_items(app.clone(), None).await.unwrap_or_default();
    let swaps = load_swaps(&app);
    let mut seen_ids = std::collections::HashSet::<i32>::new();

    // Count how many paint variants exist for each spawned item
    let mut spawn_paint_counts = std::collections::HashMap::<i32, usize>::new();
    for s in &swaps {
        if s.owned_id == s.wanted_id {
            *spawn_paint_counts.entry(s.owned_id).or_insert(0) += 1;
        }
    }

    for swap in &swaps {
        let is_spawn = swap.owned_id == swap.wanted_id;
        let multi_paint = is_spawn && spawn_paint_counts.get(&swap.owned_id).copied().unwrap_or(0) > 1;

        if !seen_ids.insert(swap.owned_id) {
            continue;
        }

        let owned_item = items.iter().find(|i| i.id == swap.owned_id);
        let wanted_item = items.iter().find(|i| i.id == swap.wanted_id);
        let display_name = if !swap.owned_name.is_empty() {
            swap.owned_name.clone()
        } else {
            owned_item.map(|i| i.product.clone()).unwrap_or_else(|| format!("Item #{}", swap.owned_id))
        };
        let image_url = owned_item.map(|i| i.image_url.clone()).unwrap_or_default();
        let swap_from = display_name.clone();
        let swap_to = if !swap.wanted_name.is_empty() {
            swap.wanted_name.clone()
        } else {
            wanted_item.map(|i| i.product.clone()).unwrap_or_else(|| format!("Item #{}", swap.wanted_id))
        };
        let swap_to_image = wanted_item.map(|i| i.image_url.clone()).unwrap_or_default();

        let slot = wanted_item.or(owned_item).map(|i| i.slot.clone()).unwrap_or_default();
        let paint_name = if multi_paint {
            "All Variants".to_string()
        } else if let Some(hex) = swap.custom_paint_hex.as_ref().filter(|h| !h.trim().is_empty()) {
            hex.clone()
        } else if swap.paint_id > 0 {
            upk::swapper::paint_label(swap.paint_id).to_string()
        } else {
            String::new()
        };

        let from_paint_name = if let Some(hex) = swap.owned_custom_hex.as_ref().filter(|h| !h.trim().is_empty()) {
            hex.clone()
        } else if let Some(pid) = swap.owned_paint_id.filter(|p| *p > 0) {
            upk::swapper::paint_label(pid).to_string()
        } else {
            String::new()
        };

        backups.push(BackupFile {
            name: display_name,
            path: format!("item_{}", swap.owned_id),
            image_url,
            swap_from,
            swap_from_paint: from_paint_name,
            swap_to,
            swap_to_image,
            slot,
            paint_name,
        });
    }

    push_title_backups(&mut backups, title_ids);
    Ok(backups)
}

fn push_title_backups(backups: &mut Vec<BackupFile>, title_ids: Vec<String>) {
    for tid in title_ids {
        let label = tid.replace('_', " ");
        backups.push(BackupFile {
            name: label.clone(),
            path: format!("title_{tid}"),
            image_url: String::new(),
            swap_from: label.clone(),
            swap_from_paint: String::new(),
            swap_to: label,
            swap_to_image: String::new(),
            slot: "Player Title".to_string(),
            paint_name: String::new(),
        });
    }
}

fn integrity_state_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(integrity::integrity_path(&dir))
}

fn load_integrity(app: &tauri::AppHandle) -> integrity::IntegrityState {
    integrity_state_path(app)
        .ok()
        .map(|p| integrity::IntegrityState::load(&p))
        .unwrap_or_default()
}

fn save_integrity(app: &tauri::AppHandle, state: &integrity::IntegrityState) -> Result<(), String> {
    let path = integrity_state_path(app)?;
    state.save(&path)
}

#[tauri::command]
async fn check_integrity(app: tauri::AppHandle) -> Result<integrity::RepairReport, String> {
    let config = get_config(app.clone()).await?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(message) = game_file_access::ensure_idle() {
            return integrity::RepairReport { repaired: false, palette_wiped: false, swaps_wiped: 0, message };
        }
        let mut state = load_integrity(&app);

        for s in load_swaps(&app) {
            if !s.asset_package.is_empty() {
                integrity::mark_swap_package(&mut state, &s.asset_package, None);
            }
        }
        let game = PathBuf::from(&config.game_dir);
        if game.is_dir() {
            if let Ok(cooked) = upk::palette::resolve_cooked_dir(&game) {
                let _ = cooked; // Integrity inspection is read-only.
            }
        }
        integrity::check_repair(&game, &state)
    }).await.map_err(|e| format!("Integrity check failed: {e}"))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GamePatchStatus {
    pub projectx_patched: bool,
    pub projectx_exists: bool,
    pub tagame_exists: bool,
    pub tagame_size: u64,
    pub tagame_valid: bool,
    pub tagame_crash_fixed: bool,
    pub cooked_dir: String,
    pub game_version: String,
    pub version_mismatch: bool,
    pub mismatch_warning: Option<String>,
}

#[tauri::command]
async fn get_game_patch_status(app: tauri::AppHandle) -> Result<GamePatchStatus, String> {
    game_file_access::ensure_idle()?;
    let config = get_config(app.clone()).await?;
    if config.game_dir.is_empty() {
        return Ok(GamePatchStatus {
            projectx_patched: false,
            projectx_exists: false,
            tagame_exists: false,
            tagame_size: 0,
            tagame_valid: false,
            tagame_crash_fixed: false,
            cooked_dir: String::new(),
            game_version: String::new(),
            version_mismatch: false,
            mismatch_warning: None,
        });
    }
    tauri::async_runtime::spawn_blocking(move || {
    let game = PathBuf::from(&config.game_dir);
    let cooked = upk::palette::resolve_cooked_dir(&game).unwrap_or(game);
    let px_path = if cooked.join("ProjectX.upk").is_file() {
        cooked.join("ProjectX.upk")
    } else {
        cooked.join("TAGame/CookedPCConsole/ProjectX.upk")
    };
    let tg_path = if cooked.join("TAGame.upk").is_file() {
        cooked.join("TAGame.upk")
    } else {
        cooked.join("TAGame/CookedPCConsole/TAGame.upk")
    };

    let game_version = integrity::detect_local_game_version(Path::new(&config.game_dir)).unwrap_or_default();
    let manifest = std::fs::read(cooked.join(".velocity-prepatched/verified-manifest.json")).ok()
        .and_then(|bytes| serde_json::from_slice::<integrity::PrepatchedManifest>(&bytes).ok());
    let manifest_valid = manifest.as_ref().is_some_and(|m| prepatched::validate_manifest(m, &game_version).is_ok());
    let matches = |name: &str, path: &Path| -> bool {
        manifest_valid && manifest.as_ref().and_then(|m| m.files.get(name)).is_some_and(|info| {
            std::fs::metadata(path).is_ok_and(|meta| meta.len() == info.size)
                && integrity::compute_file_sha256_cached(path).is_some_and(|hash| hash.eq_ignore_ascii_case(&info.sha256))
        })
    };
    let px_exists = px_path.is_file();
    let px_patched = matches("ProjectX.upk", &px_path);
    let tg_exists = tg_path.is_file();
    let tg_size = std::fs::metadata(&tg_path).map(|m| m.len()).unwrap_or(0);
    let tg_crash_fixed = matches("TAGame.upk", &tg_path);
    let tg_valid = tg_exists && tg_size > 1_000_000;
    let version_mismatch = manifest.as_ref().is_some_and(|m| m.game_version != game_version);
    let mismatch_warning = if version_mismatch { Some("Cached API files belong to a different Rocket League build. Install a matching API release.".into()) } else { None };

    Ok(GamePatchStatus {
        projectx_patched: px_patched,
        projectx_exists: px_exists,
        tagame_exists: tg_exists,
        tagame_size: tg_size,
        tagame_valid: tg_valid,
        tagame_crash_fixed: tg_crash_fixed,
        cooked_dir: cooked.to_string_lossy().to_string(),
        game_version,
        version_mismatch,
        mismatch_warning,
    })
    }).await.map_err(|e| format!("Patch status check failed: {e}"))?
}

#[tauri::command]
async fn ensure_game_patches(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let config = get_config(app.clone()).await?;
    if config.game_dir.is_empty() {
        return Ok(serde_json::json!({
            "status": "Failed",
            "details": { "error": "Game directory not configured" }
        }));
    }
    let game = PathBuf::from(&config.game_dir);
    // The only package installation path: complete, version-matched API files.
    let sync_res = integrity::sync_prepatched_upks(Some(&app), &game).await?;
    Ok(serde_json::to_value(&sync_res).unwrap_or_default())
}

#[tauri::command]
async fn force_redownload_prepatched_upks(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let config = get_config(app.clone()).await?;
    if config.game_dir.is_empty() {
        return Ok(serde_json::json!({
            "status": "Failed",
            "details": { "error": "Game directory not configured" }
        }));
    }
    let game = PathBuf::from(&config.game_dir);
    let sync_res = integrity::force_sync_prepatched_upks(Some(&app), &game).await?;
    Ok(serde_json::to_value(&sync_res).unwrap_or_default())
}

#[tauri::command]
async fn acknowledge_repair(app: tauri::AppHandle) -> Result<(), String> {
    let config = get_config(app.clone()).await?;
    let mut state = load_integrity(&app);
    integrity::acknowledge_repair(Path::new(&config.game_dir), &mut state);
    save_integrity(&app, &state)
}

#[tauri::command]
fn get_rlim_cfg() -> std::collections::BTreeMap<String, String> {
    rlim_cfg::load()
}

#[tauri::command]
fn set_rlim_cfg(changes: std::collections::BTreeMap<String, String>) -> Result<std::collections::BTreeMap<String, String>, String> {
    rlim_cfg::save(&changes)
}

#[tauri::command]
fn get_sfx_status() -> std::collections::BTreeMap<&'static str, String> {
    sfx::status()
}

#[tauri::command]
fn set_sfx(event: String, path: String) -> Result<(), String> {
    sfx::set(&event, &path)
}

#[tauri::command]
fn clear_sfx(event: String) -> Result<(), String> {
    sfx::clear(&event)
}

#[tauri::command]
fn test_sfx(event: String) {
    sfx::play(&event)
}

#[tauri::command]
fn get_name_anonymizer() -> psynet::NameAnonymizerPayload {
    let cfg = psynet::load_name_anonymizer();
    rlim_cfg::sync_anon_names(&cfg);
    cfg
}

#[tauri::command]
fn set_name_anonymizer(payload: psynet::NameAnonymizerPayload) -> Result<(), String> {
    psynet::save_name_anonymizer(&payload)?;
    rlim_cfg::sync_anon_names(&payload);
    Ok(())
}

#[tauri::command]
async fn get_palette_status(app: tauri::AppHandle) -> Result<upk::PaletteStatus, String> {
    let config = get_config(app.clone()).await?;
    let state = load_integrity(&app);
    let fp = if state.palette_active {
        Some(state.palette_fingerprint.as_str())
    } else {
        None
    };
    let mut st = if !config.game_dir.is_empty() {
        upk::palette::read_palette_status(Path::new(&config.game_dir), fp)
    } else {
        upk::PaletteStatus {
            applied: state.palette_active,
            backup_present: false,
            tagame_path: String::new(),
            backup_path: String::new(),
            fingerprint: state.palette_fingerprint.clone(),
            message: String::new(),
        }
    };
    st.applied = state.palette_active;
    Ok(st)
}

#[tauri::command]
async fn apply_rich_palette(app: tauri::AppHandle) -> Result<upk::PaletteStatus, String> {
    let config = get_config(app.clone()).await?;
    let mut state = load_integrity(&app);
    integrity::mark_palette_on(&mut state, "class_override");
    save_integrity(&app, &state)?;
    psynet::merge_palette_spoof(true)?;
    crate::applog::event("palette: activated Team_Soccar_TA.CarColorSet -> OrangeTeamV2 via PsyNet ClassPropertyConfig");

    let mut st = if !config.game_dir.is_empty() {
        upk::palette::read_palette_status(Path::new(&config.game_dir), Some("class_override"))
    } else {
        upk::PaletteStatus {
            applied: true,
            backup_present: false,
            tagame_path: String::new(),
            backup_path: String::new(),
            fingerprint: "class_override".into(),
            message: "Color palette activated via PsyNet class override.".into(),
        }
    };
    st.applied = true;
    st.message = "Color palette on. Restart Rocket League.".into();
    Ok(st)
}

#[tauri::command]
async fn restore_rich_palette(app: tauri::AppHandle) -> Result<upk::PaletteStatus, String> {
    let config = get_config(app.clone()).await?;
    let mut state = load_integrity(&app);
    integrity::mark_palette_off(&mut state);
    save_integrity(&app, &state)?;
    psynet::merge_palette_spoof(false)?;
    crate::applog::event("palette: deactivated Team_Soccar_TA.CarColorSet via PsyNet ClassPropertyConfig");

    let mut st = if !config.game_dir.is_empty() {
        upk::palette::read_palette_status(Path::new(&config.game_dir), None)
    } else {
        upk::PaletteStatus {
            applied: false,
            backup_present: false,
            tagame_path: String::new(),
            backup_path: String::new(),
            fingerprint: String::new(),
            message: "Color palette deactivated.".into(),
        }
    };
    st.applied = false;
    st.message = "Color palette off.".into();
    Ok(st)
}

#[tauri::command]
async fn validate_game_dir(path: String) -> Result<String, String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err(format!("Path does not exist: {}", path));
    }
    if !p.is_dir() {
        return Err(format!("Path is not a directory: {}", path));
    }
    let cooked = upk::palette::resolve_cooked_dir(p).map_err(|e| e.to_string())?;
    let tagame = cooked.join("TAGame.upk");
    if !tagame.exists() {
        return Err(
            "TAGame.upk not found — select …/TAGame/CookedPCConsole (or the game root; we resolve it)."
                .into(),
        );
    }
    let has_upk = fs::read_dir(&cooked)
        .map_err(|e| e.to_string())?
        .flatten()
        .any(|e| e.path().extension().and_then(|x| x.to_str()) == Some("upk"));
    if !has_upk {
        return Err("No .upk files found — make sure this is the CookedPCConsole folder.".into());
    }
    Ok(cooked.to_string_lossy().into_owned())
}

fn swaps_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("swaps.json"))
}

fn load_swaps(app: &tauri::AppHandle) -> Vec<SwapEntry> {
    let mut list: Vec<SwapEntry> = swaps_path(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let proxy_path = crate::psynet::config_dir().join("swaps.json");
    if let Ok(content) = fs::read_to_string(&proxy_path) {
        if let Ok(proxy_list) = serde_json::from_str::<Vec<SwapEntry>>(&content) {
            for entry in proxy_list {
                if !list.iter().any(|existing| {
                    existing.owned_id == entry.owned_id
                        && existing.wanted_id == entry.wanted_id
                        && existing.paint_id == entry.paint_id
                }) {
                    list.push(entry);
                }
            }
        }
    }

    let mut seen_swaps = std::collections::HashSet::new();
    let mut seen_spawns = std::collections::HashSet::new();
    let mut deduped = Vec::new();
    for entry in list.into_iter().rev() {
        if entry.owned_id == entry.wanted_id {
            // Spawner item: preserve distinct paints & custom hexes
            if seen_spawns.insert((entry.owned_id, entry.paint_id, entry.custom_paint_hex.clone())) {
                deduped.push(entry);
            }
        } else {
            // Donor swap: 1 active target per donor item
            if seen_swaps.insert(entry.owned_id) {
                deduped.push(entry);
            }
        }
    }
    deduped.reverse();
    deduped
}

fn save_swaps_checked(app: &tauri::AppHandle, swaps: &[SwapEntry]) -> Result<(), String> {
    let path = swaps_path(app).ok_or("Could not resolve the active inventory config directory")?;
    let json = serde_json::to_vec_pretty(swaps).map_err(|e| e.to_string())?;
    let proxy_path = crate::psynet::config_dir().join("swaps.json");
    for target in [&proxy_path, &path] {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Create {}: {e}", parent.display()))?;
        }
        fs::write(target, &json).map_err(|e| format!("Save inventory {}: {e}", target.display()))?;
    }
    Ok(())
}

fn save_swaps(app: &tauri::AppHandle, swaps: &[SwapEntry]) {
    if let Err(e) = save_swaps_checked(app, swaps) {
        applog::event(&format!("inventory persistence failed: {e}"));
    }
}

#[tauri::command]
async fn get_swaps(app: tauri::AppHandle) -> Result<Vec<SwapEntry>, String> {
    let mut swaps = load_swaps(&app);
    let items = get_items(app.clone(), None).await.unwrap_or_default();
    if presets::sanitize_swaps(&mut swaps, &items) {
        save_swaps(&app, &swaps);
    }
    Ok(swaps)
}

pub(crate) async fn sync_all_swaps_to_tagame(
    _app: &tauri::AppHandle, _cooked: &Path, _swaps: &[SwapEntry],
) -> Result<(), String> {
    // Inventory changes are broker state; never rewrite installed packages.
    Ok(())
}

#[tauri::command]
async fn delete_swap(app: tauri::AppHandle, owned_id: i32) -> Result<(), String> {
    restore_single_backup(app, format!("item_{owned_id}")).await.map(|_| ())
}

#[tauri::command]
async fn apply_swap(
    app: tauri::AppHandle,
    owned_id: String,
    wanted_id: String,
    owned_paint_id: Option<i32>,
    owned_custom_hex: Option<String>,
    paint_id: Option<i32>,
    custom_paint_hex: Option<String>,
) -> Result<String, String> {
    if !features::is_build_supported() {
        return Err("VelocityRL build is outdated. Please update to the latest version.".into());
    }

    let all_items = get_items(app.clone(), None).await
        .map_err(|e| format!("Failed to load items database: {}", e))?;

    let oid: i32 = owned_id.parse().unwrap_or(0);
    let wid: i32 = wanted_id.parse().unwrap_or(0);
    let wanted = all_items.iter().find(|i| i.id == wid)
        .ok_or_else(|| format!("Target item ID {wanted_id} not found in database"))?;

    let mut paint_id = paint_id.unwrap_or(0);
    if !(0..=29).contains(&paint_id) {
        return Err(format!("invalid paint id {paint_id} (use 0 for None, or 1–18)"));
    }
    if paint_id > 0 && !item_is_paintable(wanted) {
        paint_id = 0;
    }

    let owned_name = all_items.iter().find(|i| i.id == oid)
        .map(|i| i.product.clone())
        .unwrap_or_else(|| "Item".to_string());

    let mut swaps = load_swaps(&app);
    swaps.retain(|s| s.wanted_id != wid);
    let new_entry = SwapEntry {
        owned_id: if oid > 0 { oid } else { wid },
        wanted_id: wid,
        owned_name: owned_name.clone(),
        wanted_name: wanted.product.clone(),
        owned_paint_id,
        owned_custom_hex,
        paint_id,
        custom_paint_hex,
        asset_package: wanted.asset_package.clone(),
        slot: Some(wanted.slot.clone()),
        timestamp: Some(chrono::Utc::now().to_rfc3339()),
    };
    swaps.push(new_entry.clone());
    save_swaps(&app, &swaps);

    let config = get_config(app.clone()).await?;
    if config.game_dir.trim().is_empty() {
        return Err("Rocket League directory not found. Please verify your game path in Settings.".into());
    }
    let cooked = upk::swapper::resolve_cooked_dir(Path::new(&config.game_dir))
        .map_err(|e| format!("Rocket League directory not found: {e}"))?;
    sync_all_swaps_to_tagame(&app, &cooked, &swaps).await?;

    record_swap_history(&app, "swap", std::slice::from_ref(&new_entry), "");
    applog::event(&format!("swap: succeeded for product_id={}", wid));

    let paint_suffix = if paint_id > 0 {
        format!(" ({})", upk::swapper::paint_label(paint_id))
    } else {
        String::new()
    };
    Ok(format!("Successfully swapped {}{}!", wanted.product, paint_suffix))
}

#[tauri::command]
async fn spawn_item(
    app: tauri::AppHandle,
    wanted_id: String,
    paint_id: Option<i32>,
) -> Result<String, String> {
    let wid: i32 = wanted_id.parse().unwrap_or(0);
    let mut paint = paint_id.unwrap_or(0);
    let all_items_opt = get_items(app.clone(), None).await.ok();
    if let Some(ref all_items) = all_items_opt {
        if let Some(wanted) = all_items.iter().find(|i| i.id == wid) {
            if !(0..=29).contains(&paint) || !item_is_paintable(wanted) {
                paint = 0;
            }
        }
    }
    // Register item in broker memory for live session injection.
    // Only inject a RewardResult drop animation if the item is actually new (not already owned).
    let newly_added = crate::proxy::register_spawned_items(&[(wid, paint)]);

    // Pure network proxy mode: Save file on disk is not touched!
    // The proxy dynamically injects items into Products/GetPlayerProducts over WebSocket & HTTP broker.

    // Also update psynet_config.json inventory_spoof
    let mut cfg = crate::psynet::load_active_spoof_from_disk().unwrap_or_default();
    let mut inv = cfg.inventory_spoof.unwrap_or_default();
    inv.enabled = true;
    if !inv.items.iter().any(|it| it.product_id == wid && it.paint_id == paint) {
        inv.items.push(crate::psynet::InventorySpoofItemPayload {
            product_id: wid,
            paint_id: paint,
            series_id: 0,
            slot: String::new(),
            dlc: false,
        });
    }
    cfg.inventory_spoof = Some(inv);
    if let Ok(dir) = crate::psynet::find_proxy_dir() {
        let _ = crate::psynet::write_spoof(&dir, &cfg);
    }

    // Only push a RewardResult drop animation for items that were genuinely new to the inventory.
    // Skipping this for already-owned items prevents phantom "2x" count in garage.
    if !newly_added.is_empty() {
        let _ = crate::proxy::inject_reward_drop(&newly_added).await;
    }

    applog::event(&format!("spawn_item: item {wid} (paint {paint}) registered in inventory and drop injected"));
    Ok(format!("Item {wid} spawned into inventory"))
}

#[derive(serde::Deserialize, serde::Serialize, Clone, Debug)]
pub struct SpawnBatchItem {
    pub wanted_id: String,
    pub paint_id: Option<i32>,
}

#[tauri::command]
async fn make_savedata(_app: tauri::AppHandle) -> Result<String, String> {
    let save_path = savedata::ensure_or_create_savedata()
        .map_err(|e| format!("Failed to create SaveData: {e}"))?;
    applog::event(&format!("make_savedata: successfully ensured save file at {}", save_path.display()));
    Ok(format!("Save data ready at {}", save_path.display()))
}

#[tauri::command]
async fn clear_spawned_items(app: tauri::AppHandle) -> Result<(), String> {
    crate::proxy::clear_dynamic_spawned_items();
    let mut cfg = crate::psynet::load_active_spoof_from_disk().unwrap_or_default();
    if let Some(mut inv) = cfg.inventory_spoof.take() {
        inv.items.clear();
        inv.enabled = false;
        cfg.inventory_spoof = Some(inv);
        if let Ok(dir) = crate::psynet::find_proxy_dir() {
            let _ = crate::psynet::write_spoof(&dir, &cfg);
        }
    }
    let mut swaps = load_swaps(&app);
    swaps.retain(|s| !presets::is_spawned_entry(s));
    save_swaps(&app, &swaps);
    let _ = app;
    Ok(())
}

/// Remove spawned drops and crates; every other spawned item stays.
fn remove_spawned_drops(app: &tauri::AppHandle) -> usize {
    let is_drop = crate::proxy::is_container_or_drop;
    let ids: Vec<i32> =
        crate::proxy::load_active_spawned_items(None).into_iter().map(|i| i.0).filter(|&id| is_drop(id)).collect();
    crate::proxy::unregister_spawned_items(&ids);
    let mut cfg = crate::psynet::load_active_spoof_from_disk().unwrap_or_default();
    if let Some(inv) = cfg.inventory_spoof.as_mut() {
        inv.items.retain(|it| !is_drop(it.product_id));
        if let Ok(dir) = crate::psynet::find_proxy_dir() {
            let _ = crate::psynet::write_spoof(&dir, &cfg);
        }
    }
    let mut swaps = load_swaps(app);
    swaps.retain(|s| !(s.owned_id == s.wanted_id && is_drop(s.wanted_id)));
    save_swaps(app, &swaps);
    ids.len()
}

#[tauri::command]
async fn clear_spawned_drops(app: tauri::AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || remove_spawned_drops(&app))
        .await
        .map_err(|e| format!("Could not remove the drops: {e}"))
}

/// Current total spawns: spawned items (distinct product + paint) and titles.
/// The UI warns when a spawn would take this over 1250.
#[tauri::command]
async fn get_spawn_total() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let items = crate::proxy::dynamic_spawned_count();
        let titles = crate::psynet::load_spawned_titles().len();
        serde_json::json!({ "items": items, "titles": titles, "total": items + titles })
    })
    .await
    .map_err(|e| format!("Spawn count failed: {e}"))
}

#[tauri::command]
async fn spawn_titles(title_ids: Vec<String>) -> Result<usize, String> {
    let ids = crate::psynet::clean_title_ids(&title_ids);
    if ids.is_empty() {
        return Err("No titles selected".into());
    }
    let added = tauri::async_runtime::spawn_blocking(move || crate::proxy::register_title_ids(&ids))
        .await
        .map_err(|e| format!("Spawn task failed: {e}"))??;
    applog::event(&format!("spawn_titles: registered {} new title(s)", added.len()));
    Ok(added.len())
}

#[tauri::command]
async fn spawn_items_batch(
    app: tauri::AppHandle,
    items: Vec<SpawnBatchItem>,
) -> Result<usize, String> {
    if !features::is_build_supported() {
        return Err("VelocityRL build is outdated. Please update to the latest version.".into());
    }
    if items.is_empty() {
        return Ok(0);
    }
    let all_items = get_items(app.clone(), None).await
        .map_err(|e| format!("Failed to load items database: {}", e))?;

    let mut swaps = load_swaps(&app);
    let mut spawned_entries = Vec::new();
    let mut spawned_tuples = Vec::new();
    let mut count = 0;

    for entry in &items {
        let wid: i32 = entry.wanted_id.parse().unwrap_or(0);
        if let Some(wanted) = all_items.iter().find(|i| i.id == wid) {
            let mut paint_id = entry.paint_id.unwrap_or(0);
            if !(0..=29).contains(&paint_id) || !item_is_paintable(wanted) {
                paint_id = 0;
            }
            spawned_tuples.push((wid, paint_id));

            swaps.retain(|s| !(s.wanted_id == wid && s.paint_id == paint_id));
            let new_entry = SwapEntry {
                owned_id: wid,
                wanted_id: wid,
                owned_name: wanted.product.clone(),
                wanted_name: wanted.product.clone(),
                owned_paint_id: None,
                owned_custom_hex: None,
                paint_id,
                custom_paint_hex: None,
                asset_package: wanted.asset_package.clone(),
                slot: Some(wanted.slot.clone()),
                timestamp: Some(chrono::Utc::now().to_rfc3339()),
            };
            swaps.push(new_entry.clone());
            spawned_entries.push(new_entry);
            count += 1;
        }
    }

    // Register into broker memory so getplayerproducts / checkownership inject them live into session.
    // Returns only items that were actually new (not already owned) — only those get a drop animation.
    let newly_spawned = crate::proxy::register_spawned_items(&spawned_tuples);

    // Pure network proxy mode: Save file on disk is not touched!
    // The proxy dynamically injects items into Products/GetPlayerProducts over WebSocket & HTTP broker.

    // Also update psynet_config.json inventory_spoof
    let mut cfg = crate::psynet::load_active_spoof_from_disk().unwrap_or_default();
    let mut inv = cfg.inventory_spoof.unwrap_or_default();
    inv.enabled = true;
    for &(wid, paint_id) in &spawned_tuples {
        if !inv.items.iter().any(|it| it.product_id == wid && it.paint_id == paint_id) {
            inv.items.push(crate::psynet::InventorySpoofItemPayload {
                product_id: wid,
                paint_id,
                series_id: 0,
                slot: String::new(),
                dlc: false,
            });
        }
    }
    cfg.inventory_spoof = Some(inv);
    if let Ok(dir) = crate::psynet::find_proxy_dir() {
        let _ = crate::psynet::write_spoof(&dir, &cfg);
    }

    save_swaps(&app, &swaps);
    if !spawned_entries.is_empty() {
        record_swap_history(&app, "spawn", &spawned_entries, "batch spawn");
    }

    // Only push RewardResult drop animations for items that were genuinely new to the inventory —
    // avoids phantom "2x" count in garage when re-spawning already-owned items.
    if !newly_spawned.is_empty() {
        let _ = crate::proxy::inject_reward_drop(&newly_spawned).await;
    }

    applog::event(&format!("spawn_items_batch: successfully spawned {count} items into online inventory"));
    Ok(count)
}

#[derive(serde::Deserialize)]
struct DropSpawn {
    id: i32,
    amount: u32,
}

/// More than this at once makes the game stop for a long time.
const DROPS_PER_SPAWN: u32 = 500;

#[tauri::command]
async fn spawn_drops(app: tauri::AppHandle, drops: Vec<DropSpawn>) -> Result<String, String> {
    if !features::is_build_supported() {
        return Err("VelocityRL build is outdated. Please update to the latest version.".into());
    }
    let wanted: Vec<(i32, u32)> = drops
        .iter()
        .filter(|d| d.id > 0 && d.amount > 0)
        .map(|d| (d.id, d.amount.min(crate::proxy::CONTAINER_MAX)))
        .collect();
    if wanted.is_empty() {
        return Err("Pick at least one drop to spawn.".into());
    }
    if wanted.iter().map(|w| w.1).sum::<u32>() > DROPS_PER_SPAWN {
        return Err(format!("You can spawn up to {DROPS_PER_SPAWN} drops at once."));
    }
    let count = |list: &[(i32, u32)]| list.iter().map(|w| crate::proxy::get_container_quantity(w.0)).sum::<u32>();
    let owned = crate::proxy::load_active_spawned_items(None);
    let had: Vec<(i32, u32)> = wanted.iter().copied().filter(|w| owned.iter().any(|o| o.0 == w.0)).collect();
    let before = count(&had);

    let topped_up = crate::proxy::add_container_quantities(&wanted);
    let batch = wanted.iter().map(|w| SpawnBatchItem { wanted_id: w.0.to_string(), paint_id: None }).collect();
    spawn_items_batch(app, batch).await?;
    if !topped_up.is_empty() {
        let _ = crate::proxy::inject_more_containers(&topped_up).await;
    }
    let added = count(&wanted).saturating_sub(before);
    Ok(match added {
        0 => format!("You already have {} of each, the most you can have.", crate::proxy::CONTAINER_MAX),
        1 => "Spawned 1 drop.".to_string(),
        n => format!("Spawned {n} drops."),
    })
}

/// Everything VelocityRL put in the inventory as (product, paint).
fn spawned_items_with_swaps(swaps: &[SwapEntry]) -> Vec<(i32, i32)> {
    let (mut items, _) = crate::proxy::spawned_snapshot();
    for s in swaps.iter().filter(|s| s.owned_id == s.wanted_id && s.wanted_id > 0) {
        if !items.contains(&(s.wanted_id, s.paint_id)) {
            items.push((s.wanted_id, s.paint_id));
        }
    }
    items
}

// Remove every source used by the proxy, otherwise the next inventory response
// re-injects an item that the user has just restored.
fn remove_proxy_inventory_items(ids: Option<&[i32]>) -> Result<(), String> {
    if let Some(mut cfg) = crate::psynet::load_active_spoof_from_disk() {
        if let Some(inv) = cfg.inventory_spoof.as_mut() {
            inv.items.retain(|item| ids.map(|ids| !ids.contains(&item.product_id)).unwrap_or(false));
            inv.enabled = !inv.items.is_empty();
            let dir = crate::psynet::find_proxy_dir()?;
            crate::psynet::write_spoof(&dir, &cfg)?;
            tauri::async_runtime::block_on(crate::proxy::set_spoof_config(cfg));
        }
    }
    if let Some(ids) = ids {
        crate::proxy::unregister_spawned_items(ids);
    } else {
        crate::proxy::clear_dynamic_spawned_items();
    }
    Ok(())
}

#[tauri::command]
async fn restore_single_backup(app: tauri::AppHandle, path: String) -> Result<String, String> {
    if let Some(tid) = path.strip_prefix("title_").map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        let removed = tid.clone();
        tauri::async_runtime::spawn_blocking(move || crate::proxy::unregister_title_id(&removed))
            .await
            .map_err(|e| format!("Restore task failed: {e}"))??;
        record_swap_history(&app, "restore", &[], &format!("restored title {tid}"));
        applog::event(&format!("restore_single_backup: removed spawned title {tid}"));
        return Ok("Title removed. Restart Rocket League to clear its current inventory cache.".to_string());
    }
    let id = path.strip_prefix("item_").and_then(|s| s.parse::<i32>().ok())
        .filter(|id| *id > 0).ok_or("Invalid inventory entry; refresh the list and try again")?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut swaps = load_swaps(&app);
        let ids: Vec<i32> = swaps.iter().filter(|s| s.owned_id == id || s.wanted_id == id)
            .map(|s| s.wanted_id).chain(std::iter::once(id)).collect();
        // Every paint of the product(s) being restored, before they are forgotten.
        let gone: Vec<(i32, i32)> = spawned_items_with_swaps(&swaps)
            .into_iter()
            .filter(|(product, _)| ids.contains(product))
            .collect();
        swaps.retain(|s| s.owned_id != id && s.wanted_id != id);
        save_swaps_checked(&app, &swaps)?;
        remove_proxy_inventory_items(Some(&ids))?;
        rlim_cfg::push_remove(&gone);
        record_swap_history(&app, "restore", &[], &format!("restored item #{id}"));
        applog::event(&format!("restore_single_backup: removed product {id} from inventory and loadout wire"));
        Ok("Item removed. If it is still shown in game, restart Rocket League.".to_string())
    }).await.map_err(|e| format!("Restore task failed: {e}"))?
}

#[tauri::command]
async fn restore_backups(app: tauri::AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let titles = crate::proxy::clear_all_title_ids()?;
        let swaps = load_swaps(&app);
        let count = swaps.len();
        let gone = spawned_items_with_swaps(&swaps);
        save_swaps_checked(&app, &[])?;
        remove_proxy_inventory_items(None)?;
        rlim_cfg::push_remove(&gone);
        crate::proxy::clear_all_swap_files();
        record_swap_history(&app, "restore_all", &[], "restored all active items");
        applog::event(&format!("restore_backups: removed {count} entries and {titles} title(s), cleared loadout wire"));
        let summary = match (count, titles) {
            (_, 0) => format!("Removed {count} item(s)."),
            (0, _) => format!("Removed {titles} title(s)."),
            _ => format!("Removed {count} item(s) and {titles} title(s)."),
        };
        Ok(format!("{summary} If any are still shown in game, restart Rocket League."))
    }).await.map_err(|e| format!("Restore task failed: {e}"))?
}

/// "Respawn All Items": restores the spawned items, then spawns the same set again.
#[tauri::command]
async fn reswap_all(app: tauri::AppHandle) -> Result<String, String> {
    if !features::is_build_supported() {
        return Err("VelocityRL build is outdated. Please update to the latest version.".into());
    }

    let (newly_spawned, titles, items) = tauri::async_runtime::spawn_blocking(move || {
        let swaps = load_swaps(&app);
        let (mut items, counts) = crate::proxy::spawned_snapshot();
        for s in swaps.iter().filter(|s| s.owned_id == s.wanted_id && s.wanted_id > 0) {
            if !items.contains(&(s.wanted_id, s.paint_id)) {
                items.push((s.wanted_id, s.paint_id));
            }
        }
        let titles = crate::proxy::get_all_title_ids();
        if items.is_empty() && titles.is_empty() {
            return Err("No spawned items to respawn.".to_string());
        }

        // Restore.
        crate::proxy::clear_dynamic_spawned_items();

        // Spawn.
        let counts: Vec<(i32, u32)> = counts.into_iter().collect();
        crate::proxy::set_container_quantities(&counts);
        let newly_spawned = crate::proxy::register_spawned_items(&items);
        save_swaps_checked(&app, &swaps)?;
        if let Some(cfg) = crate::psynet::load_active_spoof_from_disk() {
            tauri::async_runtime::block_on(crate::proxy::set_spoof_config(cfg));
        }
        Ok((newly_spawned, titles, items.len()))
    })
    .await
    .map_err(|e| format!("Respawn task failed: {e}"))??;

    if !newly_spawned.is_empty() {
        let _ = crate::proxy::inject_reward_drop(&newly_spawned).await;
    }
    if !titles.is_empty() {
        let _ = crate::proxy::inject_title_reward_drop(&titles).await;
    }

    applog::event(&format!("respawn_all: {items} item(s), {} title(s)", titles.len()));
    Ok(match (items, titles.len()) {
        (n, 0) => format!("Respawned {n} item(s)."),
        (0, t) => format!("Respawned {t} title(s)."),
        (n, t) => format!("Respawned {n} item(s) and {t} title(s)."),
    })
}


#[tauri::command]
fn copy_to_clipboard(text: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::io::Write;
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "clip"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("clipboard failed: {e}"))?;
        if let Some(stdin) = child.stdin.as_mut() {

            let utf16: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
            stdin.write_all(&utf16).map_err(|e| format!("clipboard write failed: {e}"))?;
        }
        let _ = child.wait();
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        linux_clipboard_set("text/plain", text.as_bytes())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = text;
        Err("clipboard is not supported on this platform".into())
    }
}

/// Put `data` on the Linux clipboard as `mime` using whichever clipboard tool
/// the desktop has (`wl-copy` on Wayland, `xclip`/`xsel` on X11).
#[cfg(target_os = "linux")]
fn linux_clipboard_set(mime: &str, data: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let is_text = mime == "text/plain";
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let mut tools: Vec<(&str, Vec<&str>)> = Vec::new();
    let wl: Vec<&str> = if is_text { vec![] } else { vec!["--type", mime] };
    if wayland {
        tools.push(("wl-copy", wl.clone()));
    }
    tools.push(("xclip", vec!["-selection", "clipboard", "-t", mime, "-i"]));
    if is_text {
        tools.push(("xsel", vec!["--clipboard", "--input"]));
    }
    if !wayland {
        tools.push(("wl-copy", wl));
    }
    let mut last_err = String::new();
    for (tool, args) in tools {
        let spawned = Command::new(tool)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                last_err = format!("{tool}: {e}");
                continue;
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            if let Err(e) = stdin.write_all(data) {
                last_err = format!("{tool}: {e}");
                let _ = child.kill();
                continue;
            }
        }
        // These tools hand the selection to a background copy of themselves and
        // exit. One that stays in the foreground is serving the selection: done.
        for _ in 0..20 {
            match child.try_wait() {
                Ok(Some(status)) if !status.success() => {
                    last_err = format!("{tool} failed ({status})");
                    break;
                }
                Ok(Some(_)) => return Ok(()),
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
                Err(e) => {
                    last_err = format!("{tool}: {e}");
                    break;
                }
            }
        }
        if matches!(child.try_wait(), Ok(None)) {
            return Ok(());
        }
    }
    if last_err.is_empty() {
        Err("no clipboard tool found: install wl-clipboard (Wayland) or xclip (X11)".into())
    } else {
        Err(last_err)
    }
}

/// `file:///path` URI for the clipboard (percent-encoded as the spec requires).
#[cfg(target_os = "linux")]
fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Put a single file on the Windows clipboard as a real file (CF_HDROP), so it
/// can be pasted into Discord or Explorer instead of pasting its path as text.
#[cfg(windows)]
fn set_clipboard_file_drop(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows_sys::Win32::System::Ole::CF_HDROP;

    // DROPFILES header followed by the double-NUL-terminated wide path.
    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        x: i32,
        y: i32,
        f_nc: i32,
        f_wide: i32,
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let header = std::mem::size_of::<DropFiles>();
    let size = header + wide.len() * 2 + 2; // + one extra NUL for the list
    let mut buf = vec![0u8; size];
    let df = DropFiles { p_files: header as u32, x: 0, y: 0, f_nc: 0, f_wide: 1 };
    buf[..header].copy_from_slice(unsafe {
        std::slice::from_raw_parts(&df as *const DropFiles as *const u8, header)
    });
    let mut off = header;
    for unit in wide {
        buf[off..off + 2].copy_from_slice(&unit.to_le_bytes());
        off += 2;
    }

    // Another process may hold the clipboard briefly; retry a few times.
    let mut opened = false;
    for _ in 0..10 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            opened = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if !opened {
        return false;
    }

    let ok = unsafe {
        if EmptyClipboard() == 0 {
            false
        } else {
            let mem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, size);
            if mem.is_null() {
                false
            } else {
                let dst = GlobalLock(mem);
                if dst.is_null() {
                    GlobalFree(mem);
                    false
                } else {
                    std::ptr::copy_nonoverlapping(buf.as_ptr(), dst as *mut u8, size);
                    GlobalUnlock(mem);
                    // SetClipboardData takes ownership of `mem` on success.
                    if SetClipboardData(CF_HDROP as u32, mem as HANDLE).is_null() {
                        GlobalFree(mem);
                        false
                    } else {
                        true
                    }
                }
            }
        }
    };
    unsafe { CloseClipboard() };
    ok
}

#[tauri::command]
fn force_exit(_app: tauri::AppHandle) {
    applog::event("exit: force_exit invoked — killing proxy and exiting process");
    exit_app();
}

#[tauri::command]
fn open_external_url(url: String) {
    applog::event(&format!("open_external_url: {url}"));
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe").arg(&url).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }
}

#[tauri::command]
async fn reset_tagame_for_verify(_app: tauri::AppHandle) -> Result<String, String> {
    Err("Use Verify game files in Epic Games/Steam to restore the current build. Old local backups are never copied over updated game files.".into())
}

#[tauri::command]
async fn sync_palette_psynet_config(app: tauri::AppHandle) -> Result<(), String> {
    let state = load_integrity(&app);
    let _ = psynet::merge_palette_spoof(state.palette_active);
    applog::event(&format!("psynet: palette_spoof synced -> {}", state.palette_active));
    Ok(())
}

#[tauri::command]
async fn apply_tagame_swaps(
    app: tauri::AppHandle,
    swaps: Vec<upk::TagameSwapItem>,
) -> Result<upk::TagameSwapperStatus, String> {
    let config = get_config(app.clone()).await?;
    if config.game_dir.is_empty() {
        return Err("Game directory not set. Open Settings and select CookedPCConsole folder.".into());
    }
    let cooked = upk::swapper::resolve_cooked_dir(Path::new(&config.game_dir))
        .map_err(|e| e.to_string())?;

    let keys_txt = include_str!("../resources/keys.txt");
    let keys_map_json = include_str!("../resources/keys_map.json");

    let integrity = load_integrity(&app);
    let status = upk::swapper::apply_tagame_modifications(
        &cooked,
        &swaps,
        keys_txt,
        keys_map_json,
        Some(integrity.palette_active),
    ).map_err(|e| e.to_string())?;

    applog::event(&format!(
        "swapper: applied {} swaps",
        swaps.len()
    ));
    Ok(status)
}

#[tauri::command]
async fn restore_tagame_swaps(app: tauri::AppHandle) -> Result<upk::TagameSwapperStatus, String> {
    let config = get_config(app.clone()).await?;
    if config.game_dir.is_empty() {
        return Err("Game directory not set. Open Settings and select CookedPCConsole folder.".into());
    }
    let cooked = upk::swapper::resolve_cooked_dir(Path::new(&config.game_dir))
        .map_err(|e| e.to_string())?;

    let status = upk::swapper::restore_tagame_upk(&cooked)
        .map_err(|e| e.to_string())?;

    applog::event("swapper: restored TAGame.upk");
    Ok(status)
}

#[tauri::command]
async fn get_swapper_status(app: tauri::AppHandle) -> Result<upk::TagameSwapperStatus, String> {
    let config = get_config(app.clone()).await?;
    let tagame_path = if !config.game_dir.is_empty() {
        if let Ok(cooked) = upk::swapper::resolve_cooked_dir(Path::new(&config.game_dir)) {
            cooked.join("TAGame.upk").to_string_lossy().into_owned()
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let backup_present = if !tagame_path.is_empty() {
        let p = Path::new(&tagame_path);
        p.parent().map(|d| d.join("TAGame.upk.bak").is_file()).unwrap_or(false)
    } else {
        false
    };

    Ok(upk::TagameSwapperStatus {
        applied: false,
        backup_present,
        tagame_path,
        active_swaps: Vec::new(),
        message: "Ready".to_string(),
    })
}

#[tauri::command]
async fn get_tagame_swapper_status(app: tauri::AppHandle) -> Result<upk::TagameSwapperStatus, String> {
    get_swapper_status(app).await
}

#[tauri::command]
fn load_locale(app: tauri::AppHandle, lang: String) -> Result<serde_json::Value, String> {
    let supported = ["en", "es", "fr", "de", "pt", "it", "nl", "tr", "ru"];
    let lang = if supported.contains(&lang.as_str()) { lang } else { "en".into() };
    let filename = format!("locale_{lang}.json");
    let mut candidates = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("ui").join("locales").join(&filename));
        candidates.push(res.join("locales").join(&filename));
    }
    candidates.push(PathBuf::from("ui").join("locales").join(&filename));
    candidates.push(PathBuf::from("locales").join(&filename));
    for path in candidates {
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(value) = serde_json::from_str(&raw) {
                return Ok(value);
            }
        }
    }
    Err(format!("locale {lang} not found"))
}

#[tauri::command]
async fn revert_game_patches(_app: tauri::AppHandle) -> Result<String, String> {
    Err("Use Verify game files in Epic Games/Steam to restore the current build. Old local backups are never copied over updated game files.".into())
}

#[tauri::command]
async fn get_detected_car_body(app: tauri::AppHandle) -> Result<upk::DetectedCarInfo, String> {
    let swaps = load_swaps(&app);
    Ok(upk::decal_compiler::detect_active_car(&swaps))
}

#[tauri::command]
async fn get_custom_decal_config(app: tauri::AppHandle) -> Result<upk::CustomDecalConfig, String> {
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let path = config_dir.join("custom_decal.json");
    if path.is_file() {
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        serde_json::from_str::<upk::CustomDecalConfig>(&text).map_err(|e| e.to_string())
    } else {
        let swaps = load_swaps(&app);
        let car = upk::decal_compiler::detect_active_car(&swaps);
        Ok(upk::CustomDecalConfig {
            enabled: false,
            decal_name: None,
            car_id: Some(car.car_id),
            car_name: Some(car.car_name),
            auto_detect: true,
            diffuse_path: None,
            skin_path: None,
            roughness_path: None,
            metallic_path: None,
            normal_path: None,
            preview_base64: None,
        })
    }
}

#[tauri::command]
async fn save_custom_decal_config(app: tauri::AppHandle, config: upk::CustomDecalConfig) -> Result<(), String> {
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&config_dir).map_err(|e| e.to_string())?;
    let path = config_dir.join("custom_decal.json");
    let json = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())?;
    applog::event(&format!("custom_decal: saved config (enabled={}, car={:?})", config.enabled, config.car_name));
    Ok(())
}

#[tauri::command]
async fn import_decal_json_path(app: tauri::AppHandle, json_file_path: String) -> Result<upk::ParsedDecalPackage, String> {
    let p = Path::new(&json_file_path);
    if !p.is_file() {
        return Err(format!("File does not exist: {json_file_path}"));
    }
    let parent = p.parent();
    let content = fs::read_to_string(p).map_err(|e| format!("Failed to read decal JSON: {e}"))?;
    let parsed = upk::decal_compiler::parse_decal_json(&content, parent)?;

    let (data_dir, _) = get_catalog_dirs(&app);
    let decal_cache = data_dir.join("cache").join("decals");
    fs::create_dir_all(&decal_cache).map_err(|e| e.to_string())?;

    let mut diffuse_dds_path = None;
    let mut skin_dds_path = None;

    if let Some(ref d_path) = parsed.diffuse_path {
        if let Ok(bytes) = fs::read(d_path) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let dds = upk::decal_compiler::encode_to_dxt5_dds(&img.to_rgba8());
                let out_dds = decal_cache.join(format!("{}_diffuse.dds", parsed.package_name));
                if fs::write(&out_dds, &dds).is_ok() {
                    diffuse_dds_path = Some(out_dds.to_string_lossy().into_owned());
                }
            }
        }
    }

    if let Some(ref s_path) = parsed.skin_path {
        if let Ok(bytes) = fs::read(s_path) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let dds = upk::decal_compiler::encode_to_dxt5_dds(&img.to_rgba8());
                let out_dds = decal_cache.join(format!("{}_skin.dds", parsed.package_name));
                if fs::write(&out_dds, &dds).is_ok() {
                    skin_dds_path = Some(out_dds.to_string_lossy().into_owned());
                }
            }
        }
    }

    let cfg = upk::CustomDecalConfig {
        enabled: true,
        decal_name: Some(parsed.decal_name.clone()),
        car_id: Some(parsed.car_id),
        car_name: Some(parsed.car_name.clone()),
        auto_detect: false,
        diffuse_path: diffuse_dds_path.or_else(|| parsed.diffuse_path.clone()),
        skin_path: skin_dds_path.or_else(|| parsed.skin_path.clone()),
        roughness_path: None,
        metallic_path: None,
        normal_path: parsed.normal_path.clone(),
        preview_base64: parsed.preview_base64.clone(),
    };
    save_custom_decal_config(app.clone(), cfg).await?;

    applog::event(&format!("custom_decal: imported package '{}' for car {}", parsed.decal_name, parsed.car_name));
    Ok(parsed)
}

#[tauri::command]
async fn apply_custom_decal(
    app: tauri::AppHandle,
    diffuse_base64: Option<String>,
    skin_base64: Option<String>,
    roughness_base64: Option<String>,
    metallic_base64: Option<String>,
    _normal_base64: Option<String>,
) -> Result<String, String> {
    let config = get_config(app.clone()).await?;
    if config.game_dir.is_empty() {
        return Err("Game directory not set".into());
    }

    let swaps = load_swaps(&app);
    let detected_car = upk::decal_compiler::detect_active_car(&swaps);

    let (data_dir, _) = get_catalog_dirs(&app);
    let decal_cache = data_dir.join("cache").join("decals");
    fs::create_dir_all(&decal_cache).map_err(|e| e.to_string())?;

    let mut preview_b64 = None;
    let mut diff_path = None;
    let mut s_path = None;

    if let Some(ref diff_b64) = diffuse_base64 {
        let clean = if let Some(idx) = diff_b64.find(',') { &diff_b64[idx + 1..] } else { diff_b64 };
        let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, clean.trim())
            .map_err(|e| format!("Diffuse decode error: {e}"))?;
        let img = image::load_from_memory(&bytes).map_err(|e| format!("Failed to load diffuse image: {e}"))?;
        let rgba = img.to_rgba8();
        let dds = upk::decal_compiler::encode_to_dxt5_dds(&rgba);
        let out_dds = decal_cache.join(format!("{}_diffuse.dds", detected_car.package_name));
        fs::write(&out_dds, &dds).map_err(|e| e.to_string())?;
        diff_path = Some(out_dds.to_string_lossy().into_owned());
        preview_b64 = Some(format!("data:image/png;base64,{}", clean.trim()));
    }

    if let Some(ref skin_b64) = skin_base64 {
        let clean = if let Some(idx) = skin_b64.find(',') { &skin_b64[idx + 1..] } else { skin_b64 };
        let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, clean.trim())
            .map_err(|e| format!("Skin decode error: {e}"))?;
        let img = image::load_from_memory(&bytes).map_err(|e| format!("Failed to load skin image: {e}"))?;
        let rgba = img.to_rgba8();
        let dds = upk::decal_compiler::encode_to_dxt5_dds(&rgba);
        let out_dds = decal_cache.join(format!("{}_skin.dds", detected_car.package_name));
        fs::write(&out_dds, &dds).map_err(|e| e.to_string())?;
        s_path = Some(out_dds.to_string_lossy().into_owned());
        if preview_b64.is_none() {
            preview_b64 = Some(format!("data:image/png;base64,{}", clean.trim()));
        }
    }

    let r_bytes = roughness_base64.and_then(|b| {
        let clean = if let Some(idx) = b.find(',') { &b[idx + 1..] } else { &b };
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, clean.trim()).ok()
    });
    let m_bytes = metallic_base64.and_then(|b| {
        let clean = if let Some(idx) = b.find(',') { &b[idx + 1..] } else { &b };
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, clean.trim()).ok()
    });

    if r_bytes.is_some() || m_bytes.is_some() {
        let packed_mask = upk::decal_compiler::pack_metallic_roughness_mask(
            r_bytes.as_deref(),
            m_bytes.as_deref(),
            2048,
            2048,
        )?;
        let mask_dds = upk::decal_compiler::encode_to_dxt5_dds(&packed_mask);
        let out_mask = decal_cache.join(format!("{}_mask.dds", detected_car.package_name));
        fs::write(&out_mask, &mask_dds).map_err(|e| e.to_string())?;
    }

    let decal_cfg = upk::CustomDecalConfig {
        enabled: true,
        decal_name: Some("Custom Decal".to_string()),
        car_id: Some(detected_car.car_id),
        car_name: Some(detected_car.car_name.clone()),
        auto_detect: true,
        diffuse_path: diff_path,
        skin_path: s_path,
        roughness_path: None,
        metallic_path: None,
        normal_path: None,
        preview_base64: preview_b64,
    };
    save_custom_decal_config(app.clone(), decal_cfg).await?;

    applog::event(&format!("custom_decal: compiled and configured custom decal for {}", detected_car.car_name));
    Ok(format!("Custom decal compiled and applied for {}", detected_car.car_name))
}

#[tauri::command]
async fn import_decal_zip_path(app: tauri::AppHandle, zip_file_path: String) -> Result<upk::ParsedDecalPackage, String> {
    let p = Path::new(&zip_file_path);
    if !p.is_file() {
        return Err(format!("File does not exist: {zip_file_path}"));
    }
    let (data_dir, _) = get_catalog_dirs(&app);
    let extract_dir = data_dir.join("cache").join("decals").join(format!("pkg_{}", presets::utc_filename_stamp()));
    let bytes = fs::read(p).map_err(|e| format!("Failed to read ZIP file: {e}"))?;
    let parsed = upk::decal_compiler::extract_and_parse_decal_zip(&bytes, &extract_dir)?;

    let decal_cache = data_dir.join("cache").join("decals");
    fs::create_dir_all(&decal_cache).map_err(|e| e.to_string())?;

    let mut diffuse_dds_path = None;
    let mut skin_dds_path = None;

    if let Some(ref d_path) = parsed.diffuse_path {
        if let Ok(b) = fs::read(d_path) {
            if let Ok(img) = image::load_from_memory(&b) {
                let dds = upk::decal_compiler::encode_to_dxt5_dds(&img.to_rgba8());
                let out_dds = decal_cache.join(format!("{}_diffuse.dds", parsed.package_name));
                if fs::write(&out_dds, &dds).is_ok() {
                    diffuse_dds_path = Some(out_dds.to_string_lossy().into_owned());
                }
            }
        }
    }

    if let Some(ref s_path) = parsed.skin_path {
        if let Ok(b) = fs::read(s_path) {
            if let Ok(img) = image::load_from_memory(&b) {
                let dds = upk::decal_compiler::encode_to_dxt5_dds(&img.to_rgba8());
                let out_dds = decal_cache.join(format!("{}_skin.dds", parsed.package_name));
                if fs::write(&out_dds, &dds).is_ok() {
                    skin_dds_path = Some(out_dds.to_string_lossy().into_owned());
                }
            }
        }
    }

    let cfg = upk::CustomDecalConfig {
        enabled: true,
        decal_name: Some(parsed.decal_name.clone()),
        car_id: Some(parsed.car_id),
        car_name: Some(parsed.car_name.clone()),
        auto_detect: false,
        diffuse_path: diffuse_dds_path.or_else(|| parsed.diffuse_path.clone()),
        skin_path: skin_dds_path.or_else(|| parsed.skin_path.clone()),
        roughness_path: None,
        metallic_path: None,
        normal_path: parsed.normal_path.clone(),
        preview_base64: parsed.preview_base64.clone(),
    };
    save_custom_decal_config(app.clone(), cfg).await?;

    applog::event(&format!("custom_decal: imported ZIP package '{}' for car {}", parsed.decal_name, parsed.car_name));
    Ok(parsed)
}

#[tauri::command]
async fn upload_decal_package_bytes(
    app: tauri::AppHandle,
    filename: String,
    base64_data: String,
) -> Result<upk::ParsedDecalPackage, String> {
    let raw_bytes = if let Some(idx) = base64_data.find(',') {
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &base64_data[idx + 1..])
            .map_err(|e| format!("Base64 decode error: {e}"))?
    } else {
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &base64_data)
            .map_err(|e| format!("Base64 decode error: {e}"))?
    };

    let (data_dir, _) = get_catalog_dirs(&app);
    let extract_dir = data_dir.join("cache").join("decals").join(format!("pkg_{}", presets::utc_filename_stamp()));
    fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;

    let is_zip = filename.to_lowercase().ends_with(".zip");
    let parsed = if is_zip {
        upk::decal_compiler::extract_and_parse_decal_zip(&raw_bytes, &extract_dir)?
    } else {
        let json_str = std::str::from_utf8(&raw_bytes).map_err(|e| format!("Invalid JSON text encoding: {e}"))?;
        upk::decal_compiler::parse_decal_json(json_str, Some(&extract_dir))?
    };

    let decal_cache = data_dir.join("cache").join("decals");
    fs::create_dir_all(&decal_cache).map_err(|e| e.to_string())?;

    let mut diffuse_dds_path = None;
    let mut skin_dds_path = None;

    if let Some(ref d_path) = parsed.diffuse_path {
        if let Ok(b) = fs::read(d_path) {
            if let Ok(img) = image::load_from_memory(&b) {
                let dds = upk::decal_compiler::encode_to_dxt5_dds(&img.to_rgba8());
                let out_dds = decal_cache.join(format!("{}_diffuse.dds", parsed.package_name));
                if fs::write(&out_dds, &dds).is_ok() {
                    diffuse_dds_path = Some(out_dds.to_string_lossy().into_owned());
                }
            }
        }
    }

    if let Some(ref s_path) = parsed.skin_path {
        if let Ok(b) = fs::read(s_path) {
            if let Ok(img) = image::load_from_memory(&b) {
                let dds = upk::decal_compiler::encode_to_dxt5_dds(&img.to_rgba8());
                let out_dds = decal_cache.join(format!("{}_skin.dds", parsed.package_name));
                if fs::write(&out_dds, &dds).is_ok() {
                    skin_dds_path = Some(out_dds.to_string_lossy().into_owned());
                }
            }
        }
    }

    let cfg = upk::CustomDecalConfig {
        enabled: true,
        decal_name: Some(parsed.decal_name.clone()),
        car_id: Some(parsed.car_id),
        car_name: Some(parsed.car_name.clone()),
        auto_detect: false,
        diffuse_path: diffuse_dds_path.or_else(|| parsed.diffuse_path.clone()),
        skin_path: skin_dds_path.or_else(|| parsed.skin_path.clone()),
        roughness_path: None,
        metallic_path: None,
        normal_path: parsed.normal_path.clone(),
        preview_base64: parsed.preview_base64.clone(),
    };
    save_custom_decal_config(app.clone(), cfg).await?;

    applog::event(&format!("custom_decal: uploaded and parsed package '{}' for car {}", parsed.decal_name, parsed.car_name));
    Ok(parsed)
}

pub async fn resolve_videogamemods_url(client: &reqwest::Client, raw_url: &str) -> Option<(String, String)> {
    let clean = raw_url.trim().trim_matches('"');
    if clean.is_empty() {
        return None;
    }
    let target_url = if clean.starts_with("http://") || clean.starts_with("https://") {
        clean.to_string()
    } else {
        format!("https://videogamemods.com/vgm/rocketleague/mods/{clean}")
    };

    if !target_url.contains("videogamemods.com") || target_url.ends_with(".zip") {
        return None;
    }

    let resp = client.get(&target_url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .timeout(std::time::Duration::from_secs(15))
        .send().await.ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let html = resp.text().await.ok()?;

    if let Some(pos) = html.find("file_path") {
        let snippet = &html[pos..std::cmp::min(pos + 400, html.len())];
        let parts: Vec<&str> = snippet.split('"').collect();
        for p in parts {
            let p_clean = p.replace("\\/", "/").replace("\\\\", "").replace('\\', "");
            if p_clean.contains("communities/") && (p_clean.ends_with(".zip") || p_clean.contains("/files/")) {
                let filename = p_clean.rsplit('/').next().unwrap_or("mod.zip").to_string();
                let dl_url = format!("https://uploads.videogamemods.com/{p_clean}");
                return Some((dl_url, filename));
            }
        }
    }
    None
}

#[tauri::command]
async fn fetch_vgm_mods(
    page: Option<u32>,
    category_ids: Option<String>,
    search: Option<String>,
    sort_by: Option<String>,
) -> Result<serde_json::Value, String> {
    let p = page.unwrap_or(1);
    let s_by = sort_by.unwrap_or_else(|| "downloads".to_string());
    let mut url = format!(
        "https://videogamemods.com/api/mods/browse?gameSlug=rocketleague&communitySlug=vgm&sortBy={s_by}&page={p}"
    );

    if let Some(ref cids) = category_ids {
        let trimmed = cids.trim();
        if !trimmed.is_empty() {
            url.push_str(&format!("&categoryIds={trimmed}"));
        }
    }
    if let Some(ref q) = search {
        let trimmed = q.trim();
        if !trimmed.is_empty() {
            let encoded: String = trimmed
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' || c == '~' {
                    c.to_string()
                } else {
                    format!("%{:02X}", c as u32)
                })
                .collect();
            url.push_str(&format!("&search={encoded}"));
        }
    }

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Failed to create client: {e}"))?;

    let resp = client.get(&url).send().await.map_err(|e| format!("VGM API request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("VGM API returned HTTP status {}", resp.status()));
    }
    let data: serde_json::Value = resp.json().await.map_err(|e| format!("VGM JSON decode error: {e}"))?;
    Ok(data)
}

#[tauri::command]
async fn download_decal_from_url(
    app: tauri::AppHandle,
    url: String,
) -> Result<upk::ParsedDecalPackage, String> {
    let clean_url = url.trim();
    if clean_url.is_empty() {
        return Err("URL cannot be empty".into());
    }

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .map_err(|e| format!("Failed to create client: {e}"))?;

    let (download_url, filename) = if let Some((vgm_url, vgm_file)) = resolve_videogamemods_url(&client, clean_url).await {
        applog::event(&format!("vgm: auto-resolved '{clean_url}' -> direct CDN '{vgm_url}'"));
        (vgm_url, vgm_file)
    } else {
        let fn_part = clean_url
            .split('/')
            .last()
            .unwrap_or("package.zip")
            .split('?')
            .next()
            .unwrap_or("package.zip")
            .to_string();
        (clean_url.to_string(), fn_part)
    };

    let resp = client.get(&download_url).send().await
        .map_err(|e| format!("Download failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download failed with status: {}", resp.status()));
    }

    let bytes = resp.bytes().await
        .map_err(|e| format!("Failed to read response body: {e}"))?;

    let base64_data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes);
    upload_decal_package_bytes(app, filename, base64_data).await
}

#[tauri::command]
async fn swap_custom_decal_to_donor(
    app: tauri::AppHandle,
    donor_item_id: i32,
    decal_name: String,
    diffuse_base64: Option<String>,
    skin_base64: Option<String>,
    roughness_base64: Option<String>,
    metallic_base64: Option<String>,
    _normal_base64: Option<String>,
) -> Result<String, String> {
    let config = get_config(app.clone()).await?;
    if config.game_dir.is_empty() {
        return Err("Game directory not set. Open Settings and select CookedPCConsole folder.".into());
    }
    let cooked = upk::palette::resolve_cooked_dir(Path::new(&config.game_dir))
        .unwrap_or_else(|_| PathBuf::from(&config.game_dir));

    let all_items = get_items(app.clone(), None).await
        .map_err(|e| format!("Failed to load items database: {e}"))?;
    let donor = all_items.iter().find(|i| i.id == donor_item_id)
        .ok_or_else(|| format!("Donor decal ID {donor_item_id} not found"))?;

    let (data_dir, _) = get_catalog_dirs(&app);
    let decal_cache = data_dir.join("cache").join("decals");
    fs::create_dir_all(&decal_cache).map_err(|e| e.to_string())?;

    let mut preview_b64 = None;

    let current_cfg = get_custom_decal_config(app.clone()).await.ok();
    if diffuse_base64.is_none() && skin_base64.is_none() {
        if let Some(ref cfg) = current_cfg {
            if let Some(ref d_path) = cfg.diffuse_path {
                let donor_diff_dds = decal_cache.join(format!("{}_diffuse.dds", donor.asset_package));
                let _ = fs::copy(d_path, &donor_diff_dds);
            }
            if let Some(ref s_path) = cfg.skin_path {
                let donor_skin_dds = decal_cache.join(format!("{}_skin.dds", donor.asset_package));
                let _ = fs::copy(s_path, &donor_skin_dds);
            }
            if let Some(ref prev) = cfg.preview_base64 {
                preview_b64 = Some(prev.clone());
            }
        }
    }

    if let Some(ref diff_b64) = diffuse_base64 {
        let clean = if let Some(idx) = diff_b64.find(',') { &diff_b64[idx + 1..] } else { diff_b64 };
        if let Ok(bytes) = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, clean.trim()) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let dds = upk::decal_compiler::encode_to_dxt5_dds(&img.to_rgba8());
                let out_dds = decal_cache.join(format!("{}_diffuse.dds", donor.asset_package));
                if fs::write(&out_dds, &dds).is_ok() {
                    preview_b64 = Some(format!("data:image/png;base64,{}", clean.trim()));
                }
            }
        }
    }

    if let Some(ref skin_b64) = skin_base64 {
        let clean = if let Some(idx) = skin_b64.find(',') { &skin_b64[idx + 1..] } else { skin_b64 };
        if let Ok(bytes) = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, clean.trim()) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let dds = upk::decal_compiler::encode_to_dxt5_dds(&img.to_rgba8());
                let out_dds = decal_cache.join(format!("{}_skin.dds", donor.asset_package));
                let _ = fs::write(&out_dds, &dds);
                if preview_b64.is_none() {
                    preview_b64 = Some(format!("data:image/png;base64,{}", clean.trim()));
                }
            }
        }
    }

    let r_bytes = roughness_base64.and_then(|b| {
        let clean = if let Some(idx) = b.find(',') { &b[idx + 1..] } else { &b };
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, clean.trim()).ok()
    });
    let m_bytes = metallic_base64.and_then(|b| {
        let clean = if let Some(idx) = b.find(',') { &b[idx + 1..] } else { &b };
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, clean.trim()).ok()
    });

    if r_bytes.is_some() || m_bytes.is_some() {
        if let Ok(packed_mask) = upk::decal_compiler::pack_metallic_roughness_mask(
            r_bytes.as_deref(),
            m_bytes.as_deref(),
            2048,
            2048,
        ) {
            let mask_dds = upk::decal_compiler::encode_to_dxt5_dds(&packed_mask);
            let out_mask = decal_cache.join(format!("{}_mask.dds", donor.asset_package));
            let _ = fs::write(&out_mask, &mask_dds);
        }
    }

    let mut swaps = load_swaps(&app);
    swaps.retain(|s| s.owned_id != donor_item_id);
    let new_entry = SwapEntry {
        owned_id: donor_item_id,
        wanted_id: 990301,
        owned_name: donor.product.clone(),
        wanted_name: decal_name.clone(),
        owned_paint_id: None,
        owned_custom_hex: None,
        paint_id: 0,
        custom_paint_hex: None,
        asset_package: donor.asset_package.clone(),
        slot: Some("Decal".to_string()),
        timestamp: Some(chrono::Utc::now().to_rfc3339()),
    };
    swaps.push(new_entry.clone());
    save_swaps(&app, &swaps);

    let decal_cfg = upk::CustomDecalConfig {
        enabled: true,
        decal_name: Some(decal_name.clone()),
        car_id: Some(donor.id),
        car_name: Some(donor.product.clone()),
        auto_detect: false,
        diffuse_path: Some(decal_cache.join(format!("{}_diffuse.dds", donor.asset_package)).to_string_lossy().into_owned()),
        skin_path: Some(decal_cache.join(format!("{}_skin.dds", donor.asset_package)).to_string_lossy().into_owned()),
        roughness_path: None,
        metallic_path: None,
        normal_path: None,
        preview_base64: preview_b64,
    };
    let _ = save_custom_decal_config(app.clone(), decal_cfg.clone()).await;

    let cooked_decals_dir = cooked.join("decals");
    let _ = fs::create_dir_all(&cooked_decals_dir);

    if let Some(ref d_path) = decal_cfg.diffuse_path {
        let p = Path::new(d_path);
        if let Some(fname) = p.file_name() {
            let target = cooked_decals_dir.join(fname);
            let _ = fs::copy(p, &target);
        }
    }

    if let Some(ref s_path) = decal_cfg.skin_path {
        let p = Path::new(s_path);
        if let Some(fname) = p.file_name() {
            let target = cooked_decals_dir.join(fname);
            let _ = fs::copy(p, &target);
        }
    }

    let _ = sync_all_swaps_to_tagame(&app, &cooked, &swaps).await;
    record_swap_history(&app, "custom_decal_swap", std::slice::from_ref(&new_entry), "");

    applog::event(&format!("swap_custom_decal_to_donor: swapped '{}' -> '{}'", donor.product, decal_name));
    Ok(format!("Swapped {} with {} successfully! Restart Rocket League to see it.", donor.product, decal_name))
}

pub fn user_rl_logs_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let profile = std::env::var("USERPROFILE").ok()?;
        let p = PathBuf::from(profile);
        let candidates = [
            p.join("Documents").join("My Games").join("Rocket League").join("TAGame").join("Logs"),
            p.join("OneDrive").join("Documents").join("My Games").join("Rocket League").join("TAGame").join("Logs"),
            p.join("OneDrive").join("Documentos").join("My Games").join("Rocket League").join("TAGame").join("Logs"),
            p.join("Documentos").join("My Games").join("Rocket League").join("TAGame").join("Logs"),
        ];
        for c in &candidates {
            if c.exists() {
                return Some(c.clone());
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for docs in crate::linux_env::all_documents_dirs() {
            let logs = docs.join("My Games/Rocket League/TAGame/Logs");
            if logs.exists() {
                return Some(logs);
            }
        }
    }
    None
}

#[tauri::command]
async fn export_diagnostics(app: tauri::AppHandle) -> Result<String, String> {
    use std::io::Write;
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let logs_dir = app
        .path()
        .app_log_dir()
        .unwrap_or_else(|_| config_dir.clone());

    let out_dir = config_dir.join("diagnostics");
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let stamp = presets::utc_filename_stamp();
    let zip_path = out_dir.join(format!("velocityrl-diagnostics-{stamp}.zip"));

    let zip_file = fs::File::create(&zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(zip_file);
    let opts =
        zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let add_file = |zip: &mut zip::ZipWriter<std::fs::File>, name: &str, path: &Path| {
        let read_result = fs::read(path).or_else(|_| {
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                if let Ok(mut file) = std::fs::OpenOptions::new()
                    .read(true)
                    .share_mode(7)
                    .open(path)
                {
                    let mut data = Vec::new();
                    if std::io::Read::read_to_end(&mut file, &mut data).is_ok() {
                        return Ok(data);
                    }
                }
            }
            Err(std::io::Error::new(std::io::ErrorKind::Other, "could not read file"))
        });

        if let Ok(data) = read_result {
            if zip.start_file(name, opts).is_ok() {
                let _ = zip.write_all(&data);
            }
        }
    };

    for f in ["config.json", "swaps.json", "items.ver", "integrity.json"] {
        add_file(&mut zip, f, &config_dir.join(f));
    }
    if let Ok(entries) = fs::read_dir(&logs_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    add_file(&mut zip, &format!("logs/{name}"), &p);
                }
            }
        }
    }

    if let Some(rl_logs) = user_rl_logs_dir() {
        let launch_log = rl_logs.join("Launch.log");
        if launch_log.exists() {
            add_file(&mut zip, "game_logs/Launch.log", &launch_log);
        }
        if let Ok(entries) = fs::read_dir(&rl_logs) {
            let mut backup_logs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map_or(false, |s| s.starts_with("Launch-backup") && s.ends_with(".log"))
                })
                .collect();
            backup_logs.sort_by(|a, b| b.cmp(a));
            for backup in backup_logs.into_iter().take(2) {
                if let Some(name) = backup.file_name().and_then(|n| n.to_str()) {
                    add_file(&mut zip, &format!("game_logs/{name}"), &backup);
                }
            }
        }
    }

    // Network capture (monitor events, UDP datagrams, pcap), same as the
    // Network Monitor dump, so it is collected even when the tab is hidden.
    match network_dump::capture_files() {
        Ok(files) => {
            for (name, bytes) in files {
                if zip.start_file(format!("network/{name}"), opts).is_ok() {
                    let _ = zip.write_all(&bytes);
                }
            }
        }
        Err(e) => {
            if zip.start_file("network/ERROR.txt", opts).is_ok() {
                let _ = zip.write_all(e.as_bytes());
            }
        }
    }

    if let Ok(cfg) = psynet::get_psynet_config_json().await {
        if zip.start_file("psynet_config.json", opts).is_ok() {
            let _ = zip.write_all(cfg.as_bytes());
        }
    }
    if let Ok(dir) = psynet::resolve_proxy_dir_for_diag() {
        if zip.start_file("proxy_dir.txt", opts).is_ok() {
            let _ = zip.write_all(dir.to_string_lossy().as_bytes());
        }
        for log_name in ["psynet_proxy.log", "start_from_app.log", "real_skill.json"] {
            let log_file = dir.join(log_name);
            add_file(&mut zip, &format!("proxy/{log_name}"), &log_file);
        }
    }
    if let Ok(info) = applog::get_debug_info(app.clone()) {
        let mut sys = String::new();
        for (k, v) in &info {
            sys.push_str(&format!("{k}: {v}\n"));
        }
        sys.push_str(&format!(
            "app_version: {}\nbuild_number: {}\nbuild_hash: {}\n",
            env!("CARGO_PKG_VERSION"),
            env!("VRL_BUILD_NUMBER"),
            env!("VRL_BUILD_HASH")
        ));
        if zip.start_file("system.txt", opts).is_ok() {
            let _ = zip.write_all(sys.as_bytes());
        }
    }

    let health = psynet::verify_config_psynet_live().await;
    if let Ok(h_json) = serde_json::to_string_pretty(&health) {
        if zip.start_file("config_psynet_health.json", opts).is_ok() {
            let _ = zip.write_all(h_json.as_bytes());
        }
    }

    // summary.txt: what happened, in plain words, before anyone opens the raw logs.
    {
        use sha2::{Digest, Sha256};
        let mut sum = String::new();
        sum.push_str(&format!(
            "VelocityRL diagnostics {}\napp {} (build {})\n\n== Game files ==\n",
            presets::utc_filename_stamp(),
            env!("CARGO_PKG_VERSION"),
            env!("VRL_BUILD_NUMBER")
        ));
        let game_dir = get_config(app.clone()).await.map(|c| c.game_dir).unwrap_or_default();
        let cooked = upk::palette::resolve_cooked_dir(Path::new(&game_dir)).unwrap_or_else(|_| PathBuf::from(&game_dir));
        let tagame = [cooked.join("TAGame.upk"), cooked.join("TAGame/CookedPCConsole/TAGame.upk")]
            .into_iter()
            .find(|p| p.is_file());
        match tagame.and_then(|p| fs::read(&p).ok().map(|b| (p, b))) {
            Some((p, bytes)) => {
                let sha: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
                let manifest = fs::read_to_string(cooked.join(".velocity-prepatched/verified-manifest.json")).unwrap_or_default();
                sum.push_str(&format!(
                    "TAGame.upk: {} bytes, sha256 {}...\nmatches the verified prepatched manifest: {}\n",
                    bytes.len(),
                    &sha[..16],
                    if manifest.is_empty() { "no manifest found" } else if manifest.contains(&sha) { "yes" } else { "NO (stock or modified differently)" }
                ));
                let _ = p;
            }
            None => sum.push_str("TAGame.upk: not found (game folder not set or moved)\n"),
        }
        sum.push_str("\n== Settings (only on/off style values) ==\n");
        let cfg = rlim_cfg::load();
        for key in ["RLIM.Clock.v1", "RLIM.ClockFormat.v1", "RLIM.ForcePaint.v1"] {
            sum.push_str(&format!("{key} = {}\n", cfg.get(key).map(String::as_str).unwrap_or("(unset)")));
        }
        sum.push_str("\n== Real inventory capture ==\n");
        match fs::metadata(psynet::config_dir().join("real_inventory.json")) {
            Ok(m) => sum.push_str(&format!(
                "saved: {} bytes, written {}s ago\n",
                m.len(),
                m.modified().ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs()).unwrap_or(0)
            )),
            Err(_) => sum.push_str("not captured yet (needs one inventory reply while the proxy is on)\n"),
        }
        sum.push_str("\n== Game log (Launch.log) ==\n");
        match user_rl_logs_dir().map(|d| d.join("Launch.log")).and_then(|p| fs::read(p).ok()) {
            Some(b) => sum.push_str(&diag_summary::digest_game_log(&String::from_utf8_lossy(&b))),
            None => sum.push_str("Launch.log not found\n"),
        }
        sum.push_str("\n== App log ==\n");
        match fs::read(logs_dir.join("launch.log")) {
            Ok(b) => sum.push_str(&diag_summary::digest_app_log(&String::from_utf8_lossy(&b))),
            Err(_) => sum.push_str("launch.log not found\n"),
        }
        if zip.start_file("summary.txt", opts).is_ok() {
            let _ = zip.write_all(sum.as_bytes());
        }
    }

    let _ = zip.finish();

    #[cfg(windows)]
    {
        // Put the actual zip on the clipboard as a file, not its path as text.
        let mut copied = set_clipboard_file_drop(&zip_path);
        if !copied {
            // Fall back to a PowerShell file-drop list (also a file, never text).
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let escaped = zip_path.to_string_lossy().replace('\'', "''");
            let ps_cmd = format!(
                "Add-Type -AssemblyName System.Windows.Forms; $c = New-Object System.Collections.Specialized.StringCollection; [void]$c.Add('{escaped}'); [System.Windows.Forms.Clipboard]::SetFileDropList($c)"
            );
            copied = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }
        if !copied {
            applog::event("diagnostics: could not copy the zip to the clipboard");
        }
    }

    #[cfg(target_os = "linux")]
    {
        // The file itself (what a file manager's "copy" does), so it can be
        // pasted into a chat; the path is also what the UI shows.
        let uri = format!("{}\r\n", file_uri(&zip_path));
        if linux_clipboard_set("text/uri-list", uri.as_bytes()).is_err() {
            applog::event("diagnostics: could not copy the zip to the clipboard");
        }
    }

    let path_str = zip_path.to_string_lossy().into_owned();
    applog::event(&format!("diagnostics: exported {path_str}"));
    Ok(path_str)
}

#[tauri::command]
async fn report_diagnostic(payload: serde_json::Value) -> Result<(), String> {
    applog::event(&format!(
        "frontend diagnostic: event={} context={} message={}",
        payload.get("event").and_then(|v| v.as_str()).unwrap_or(""),
        payload.get("context").and_then(|v| v.as_str()).unwrap_or(""),
        payload.get("message").and_then(|v| v.as_str()).unwrap_or("")
    ));
    send_diagnostic(payload).await;
    Ok(())
}

#[derive(Serialize, Clone)]
struct DetectedInstall {
    label: String,
    path: String,
    /// Game build (e.g. 261031.63733.533021), empty if unknown. Lets the UI
    /// tell an outdated install apart from the current one.
    version: String,
}

/// Like `resolve_cooked_dir`, but also recognises an install whose TAGame.upk
/// is missing (e.g. mid-repair, before the prepatched files are downloaded),
/// as long as its CookedPCConsole still holds the engine packages.
pub(crate) fn detect_install_cooked_dir(p: &Path) -> Result<PathBuf, String> {
    if let Ok(cooked) = upk::palette::resolve_cooked_dir(p) {
        return Ok(cooked);
    }
    let base = if p.is_file() { p.parent().unwrap_or(p) } else { p };
    let mut dir = Some(base);
    for _ in 0..5 {
        let Some(d) = dir else { break };
        for cand in [d.to_path_buf(), d.join("CookedPCConsole"), d.join("TAGame").join("CookedPCConsole")] {
            if cand.join("Engine.upk").is_file() || cand.join("Core.upk").is_file() {
                return Ok(cand);
            }
        }
        dir = d.parent();
    }
    Err(format!("no Rocket League install at {}", p.display()))
}

#[tauri::command]
async fn detect_game_dir() -> Result<Vec<DetectedInstall>, String> {
    let mut results: Vec<DetectedInstall> = Vec::new();

    let add_unique = |list: &mut Vec<DetectedInstall>, label: &str, path: String| {
        if !list.iter().any(|e| e.path.eq_ignore_ascii_case(&path)) {
            let version = integrity::detect_local_game_version(Path::new(&path)).unwrap_or_default();
            list.push(DetectedInstall { label: label.to_string(), path, version });
        }
    };

    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;

        // 1. Check running Rocket League process first
        if let Some((_, pid)) = crate::psynet::rocket_league_process() {
            if let Some(exe_path) = crate::winprobe::process_path(pid) {
                if let Ok(cooked) = detect_install_cooked_dir(&exe_path) {
                    add_unique(&mut results, "Running Rocket League", cooked.to_string_lossy().into_owned());
                }
            }
        }

        // 2. Steam Registry lookup: HKCU\Software\Valve\Steam -> SteamPath & libraryfolders.vdf
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let mut steam_dirs: Vec<PathBuf> = Vec::new();
        if let Ok(key) = hkcu.open_subkey(r"Software\Valve\Steam") {
            if let Ok(steam_path) = key.get_value::<String, _>("SteamPath") {
                steam_dirs.push(PathBuf::from(steam_path));
            }
        }
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        for subkey in &[r"SOFTWARE\Valve\Steam", r"SOFTWARE\WOW6432Node\Valve\Steam"] {
            if let Ok(key) = hklm.open_subkey(subkey) {
                if let Ok(install_path) = key.get_value::<String, _>("InstallPath") {
                    steam_dirs.push(PathBuf::from(install_path));
                }
            }
        }

        for steam_root in steam_dirs {
            let mut library_paths = vec![steam_root.join("steamapps")];
            let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
            if let Ok(vdf) = std::fs::read_to_string(&vdf_path) {
                for line in vdf.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("\"path\"") {
                        if let Some(p) = trimmed.split('"').nth(3) {
                            let clean_p = p.replace(r"\\", r"\");
                            library_paths.push(PathBuf::from(clean_p).join("steamapps"));
                        }
                    }
                }
            }
            for lib in library_paths {
                for folder in &["rocketleague", "Rocket League"] {
                    let candidate = lib.join("common").join(folder);
                    if let Ok(cooked) = detect_install_cooked_dir(&candidate) {
                        add_unique(&mut results, "Steam", cooked.to_string_lossy().into_owned());
                    }
                }
            }
        }

        // 3. Scan Windows Uninstall Registry for Rocket League (Steam, Epic, standalone)
        for hkey in &[HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            let root = RegKey::predef(*hkey);
            for uninstall_base in &[
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            ] {
                if let Ok(key) = root.open_subkey(uninstall_base) {
                    for subkey_name in key.enum_keys().filter_map(|k| k.ok()) {
                        if let Ok(sub) = key.open_subkey(&subkey_name) {
                            let display_name: String = sub.get_value("DisplayName").unwrap_or_default();
                            let is_match = subkey_name.eq_ignore_ascii_case("Sugar")
                                || subkey_name.eq_ignore_ascii_case("Steam App 252950")
                                || display_name.to_lowercase().contains("rocket league");
                            if is_match {
                                if let Ok(loc) = sub.get_value::<String, _>("InstallLocation") {
                                    if !loc.is_empty() {
                                        if let Ok(cooked) = detect_install_cooked_dir(Path::new(&loc)) {
                                            let label = if subkey_name.contains("252950") || loc.to_lowercase().contains("steam") {
                                                "Steam"
                                            } else {
                                                "Epic Games"
                                            };
                                            add_unique(&mut results, label, cooked.to_string_lossy().into_owned());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 4. Epic Games Launcher Manifests (.item files)
        let mut manifest_dirs: Vec<PathBuf> = Vec::new();
        if let Ok(pd) = std::env::var("ProgramData") {
            manifest_dirs.push(PathBuf::from(pd).join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests"));
        }
        manifest_dirs.push(PathBuf::from(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests"));
        if let Ok(key) = hklm.open_subkey(r"SOFTWARE\Epic Games\EpicGamesLauncher") {
            if let Ok(app_data) = key.get_value::<String, _>("AppDataPath") {
                manifest_dirs.push(PathBuf::from(app_data).join("Manifests"));
            }
        }
        if let Ok(key) = hklm.open_subkey(r"SOFTWARE\WOW6432Node\Epic Games\EpicGamesLauncher") {
            if let Ok(app_data) = key.get_value::<String, _>("AppDataPath") {
                manifest_dirs.push(PathBuf::from(app_data).join("Manifests"));
            }
        }
        if let Ok(key) = hkcu.open_subkey(r"Software\Epic Games\EpicGamesLauncher") {
            if let Ok(app_data) = key.get_value::<String, _>("AppDataPath") {
                manifest_dirs.push(PathBuf::from(app_data).join("Manifests"));
            }
        }
        for manifest_dir in manifest_dirs {
            if manifest_dir.is_dir() {
                if let Ok(entries) = fs::read_dir(&manifest_dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.extension().and_then(|e| e.to_str()) != Some("item") { continue; }
                        if let Ok(content) = fs::read_to_string(&path) {
                            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                                let is_rl = json.get("AppName")
                                    .and_then(|v| v.as_str())
                                    .map_or(false, |s| s.eq_ignore_ascii_case("Sugar"))
                                    || json.get("DisplayName")
                                        .and_then(|v| v.as_str())
                                        .map_or(false, |s| s.to_lowercase().contains("rocket league"));
                                if is_rl {
                                    if let Some(loc) = json.get("InstallLocation").and_then(|v| v.as_str()) {
                                        if let Ok(cooked) = detect_install_cooked_dir(Path::new(loc)) {
                                            add_unique(&mut results, "Epic Games", cooked.to_string_lossy().into_owned());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        // 1. Check currently running Rocket League process via /proc
        if let Some((pid, _)) = crate::winprobe::find_process_any(&["rocketleague.exe", "rocketleague"]) {
            if let Some(exe_path) = crate::winprobe::process_path(pid) {
                if let Ok(cooked) = detect_install_cooked_dir(&exe_path) {
                    add_unique(&mut results, "Running Rocket League", cooked.to_string_lossy().into_owned());
                }
            }
        }

        // 2. Check candidate user homes for Steam, Heroic, Lutris, Bottles, Wine
        let homes = crate::psynet::candidate_user_homes();
        for home_path in &homes {
            // Steam
            let steam_roots = [
                home_path.join(".local/share/Steam"),
                home_path.join(".steam/steam"),
                home_path.join(".steam/root"),
                home_path.join(".var/app/com.valvesoftware.Steam/data/Steam"),
                home_path.join("snap/steam/common/.local/share/Steam"),
            ];

            let mut library_paths = Vec::new();
            for sr in &steam_roots {
                library_paths.push(sr.join("steamapps"));
                let vdf_path = sr.join("steamapps/libraryfolders.vdf");
                if let Ok(vdf) = std::fs::read_to_string(&vdf_path) {
                    for line in vdf.lines() {
                        let trimmed = line.trim();
                        if trimmed.starts_with("\"path\"") {
                            if let Some(p) = trimmed.split('"').nth(3) {
                                library_paths.push(std::path::PathBuf::from(p).join("steamapps"));
                            }
                        }
                    }
                }
            }

            for sa in &library_paths {
                let cooked = sa.join("common/rocketleague/TAGame/CookedPCConsole");
                if cooked.join("TAGame.upk").exists() {
                    add_unique(&mut results, "Steam", cooked.to_string_lossy().into_owned());
                }
            }

            // Epic Games Launcher for Linux: it records every install folder.
            for dir in crate::linux_env::epic_rocket_league_dirs(home_path) {
                let cand = dir.join("TAGame/CookedPCConsole");
                if cand.join("TAGame.upk").exists() {
                    add_unique(&mut results, "Epic Games Launcher", cand.to_string_lossy().into_owned());
                }
            }

            // Heroic Games Launcher
            let heroic_cands = [
                home_path.join("Games/Heroic/rocketleague/TAGame/CookedPCConsole"),
                home_path.join("Games/rocketleague/TAGame/CookedPCConsole"),
                home_path.join(".var/app/com.heroicgameslauncher.hgl/Games/rocketleague/TAGame/CookedPCConsole"),
            ];
            for cand in &heroic_cands {
                if cand.join("TAGame.upk").exists() {
                    add_unique(&mut results, "Heroic Games Launcher", cand.to_string_lossy().into_owned());
                }
            }

            // Heroic GamesConfig JSON files (custom install paths & prefixes)
            for cfg_dir in &[
                home_path.join(".config/heroic/GamesConfig"),
                home_path.join(".var/app/com.heroicgameslauncher.hgl/config/heroic/GamesConfig"),
            ] {
                if let Ok(entries) = std::fs::read_dir(cfg_dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.extension().and_then(|e| e.to_str()) != Some("json") {
                            continue;
                        }
                        if let Ok(raw) = std::fs::read_to_string(&path) {
                            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                                if let Some(ip) = json.get("installPath").and_then(|p| p.as_str()) {
                                    let cand = std::path::PathBuf::from(ip).join("TAGame/CookedPCConsole");
                                    if cand.join("TAGame.upk").exists() {
                                        add_unique(&mut results, "Heroic Games Launcher", cand.to_string_lossy().into_owned());
                                    }
                                }
                                if let Some(wp) = json.get("winePrefix").and_then(|p| p.as_str()) {
                                    let cand = std::path::PathBuf::from(wp).join("drive_c/Program Files/Epic Games/rocketleague/TAGame/CookedPCConsole");
                                    if cand.join("TAGame.upk").exists() {
                                        add_unique(&mut results, "Heroic Games Launcher", cand.to_string_lossy().into_owned());
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Lutris
            let lutris_cands = [
                home_path.join("Games/rocketleague/drive_c/Program Files/Epic Games/rocketleague/TAGame/CookedPCConsole"),
                home_path.join("Games/rocket-league/drive_c/Program Files/Epic Games/rocketleague/TAGame/CookedPCConsole"),
                home_path.join("Games/epic-games-store/drive_c/Program Files/Epic Games/rocketleague/TAGame/CookedPCConsole"),
                home_path.join("Games/rocketleague/TAGame/CookedPCConsole"),
                home_path.join("Games/rocket-league/TAGame/CookedPCConsole"),
            ];
            for cand in &lutris_cands {
                if cand.join("TAGame.upk").exists() {
                    add_unique(&mut results, "Lutris (Epic Games)", cand.to_string_lossy().into_owned());
                }
            }

            // Bottles (Flatpak and native)
            for bottles_dir in &[
                home_path.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
                home_path.join(".local/share/bottles/bottles"),
            ] {
                if let Ok(entries) = std::fs::read_dir(bottles_dir) {
                    for entry in entries.flatten() {
                        for sub in &[
                            "drive_c/Program Files/Epic Games/rocketleague/TAGame/CookedPCConsole",
                            "drive_c/Program Files (x86)/Epic Games/rocketleague/TAGame/CookedPCConsole",
                            "drive_c/rocketleague/TAGame/CookedPCConsole",
                        ] {
                            let cand = entry.path().join(sub);
                            if cand.join("TAGame.upk").exists() {
                                add_unique(&mut results, "Bottles", cand.to_string_lossy().into_owned());
                            }
                        }
                    }
                }
            }

            // Wine default
            for sub in &[
                "drive_c/Program Files/Epic Games/rocketleague/TAGame/CookedPCConsole",
                "drive_c/Program Files (x86)/Epic Games/rocketleague/TAGame/CookedPCConsole",
                "drive_c/rocketleague/TAGame/CookedPCConsole",
            ] {
                let cand = home_path.join(".wine").join(sub);
                if cand.join("TAGame.upk").exists() {
                    add_unique(&mut results, "Wine", cand.to_string_lossy().into_owned());
                }
            }
        }

        // Custom $WINEPREFIX
        if let Ok(wp) = std::env::var("WINEPREFIX") {
            for sub in &[
                "drive_c/Program Files/Epic Games/rocketleague/TAGame/CookedPCConsole",
                "drive_c/Program Files (x86)/Epic Games/rocketleague/TAGame/CookedPCConsole",
                "drive_c/rocketleague/TAGame/CookedPCConsole",
            ] {
                let cand = std::path::PathBuf::from(&wp).join(sub);
                if cand.join("TAGame.upk").exists() {
                    add_unique(&mut results, "Wine ($WINEPREFIX)", cand.to_string_lossy().into_owned());
                }
            }
        }
    }

    // A running game stays first; otherwise newest build first, so an old
    // leftover install (e.g. a stale Steam copy) never outranks the current one.
    // Versions are fixed-width digits, so string order is build order.
    results.sort_by(|a, b| {
        let running = |i: &DetectedInstall| i.label.starts_with("Running");
        running(b).cmp(&running(a)).then_with(|| b.version.cmp(&a.version))
    });

    Ok(results)
}

#[derive(Serialize)]
struct BuildInfo {
    version: &'static str,
    build_number: &'static str,
    build_hash: &'static str,
    build_id: i64,
}

#[tauri::command]
fn get_build_info() -> BuildInfo {
    BuildInfo {
        version: env!("CARGO_PKG_VERSION"),
        build_number: env!("VRL_BUILD_NUMBER"),
        build_hash: env!("VRL_BUILD_HASH"),
        build_id: features::VRL_BUILD_ID,
    }
}

#[tauri::command]
async fn check_for_updates(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = match app.updater_builder().build() {
        Ok(u) => u,
        Err(e) => {
            applog::event(&format!("updater: builder failed (ignored): {e}"));
            return Ok(None);
        }
    };
    match updater.check().await {
        Ok(Some(update)) => {
            applog::event(&format!("updater: update available v{}", update.version));
            Ok(Some(update.version))
        }
        Ok(None) => {
            applog::event("updater: no update available");
            Ok(None)
        }
        Err(e) => {
            applog::event(&format!("updater: check failed (ignored): {e}"));
            Ok(None)
        }
    }
}

#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;
    use tauri::Emitter;
    // On Windows the installer replaces the running app, which exits here.
    let handle = app.clone();
    let updater = app
        .updater_builder()
        .on_before_exit(move || {
            psynet::kill_proxy_on_exit();
            applog::mark_clean_exit();
            handle.cleanup_before_exit();
        })
        .build()
        .map_err(|e| e.to_string())?;
    match updater.check().await {
        Ok(Some(update)) => {
            applog::event(&format!("updater: downloading v{}", update.version));
            let progress = app.clone();
            let (mut done, mut shown) = (0u64, 0u64);
            update
                .download_and_install(
                    move |chunk, total| {
                        done += chunk as u64;
                        let percent = total.filter(|t| *t > 0).map_or(0, |t| (done * 100 / t).min(100));
                        if percent != shown {
                            shown = percent;
                            let _ = progress.emit("updater://progress", serde_json::json!({ "percent": percent }));
                        }
                    },
                    || {},
                )
                .await
                .map_err(|e| {
                    applog::event(&format!("updater: install failed: {e}"));
                    e.to_string()
                })?;

            applog::event("updater: install finished");
            Ok(())
        }
        Ok(None) => {
            applog::event("updater: install skipped (no update)");
            Ok(())
        }
        Err(e) => {
            applog::event(&format!("updater: install check failed: {e}"));
            Err(e.to_string())
        }
    }
}

#[tauri::command]
async fn apply_rlim_modifications(
    app: tauri::AppHandle,
    config: upk::RlimMasterConfig,
) -> Result<upk::RlimEngineStatus, String> {
    let main_cfg = get_config(app.clone()).await?;
    if main_cfg.game_dir.is_empty() {
        return Err("Game directory not set".to_string());
    }
    let game_path = PathBuf::from(&main_cfg.game_dir);
    upk::apply_rlim_suite(&game_path, &config).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_rlim_config(app: tauri::AppHandle) -> Result<upk::RlimMasterConfig, String> {
    let cfg_path = app.path().app_config_dir().map_err(|e| e.to_string())?.join("rlim_config.json");
    if cfg_path.is_file() {
        let content = fs::read_to_string(cfg_path).map_err(|e| e.to_string())?;
        serde_json::from_str(&content).map_err(|e| e.to_string())
    } else {
        Ok(upk::RlimMasterConfig::default())
    }
}

#[tauri::command]
async fn save_rlim_config(app: tauri::AppHandle, config: upk::RlimMasterConfig) -> Result<(), String> {
    let cfg_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&cfg_dir).map_err(|e| e.to_string())?;
    let content = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    fs::write(cfg_dir.join("rlim_config.json"), content).map_err(|e| e.to_string())
}

#[tauri::command]
async fn app_window_minimize(app: tauri::AppHandle) -> Result<(), String> {
    // Minimising always goes to the taskbar; only closing can go to the tray.
    if let Some(win) = app.get_webview_window("main") {
        win.minimize().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn app_window_toggle_maximize(app: tauri::AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("main") {
        let is_max = win.is_maximized().map_err(|e| e.to_string())?;
        if is_max {
            win.unmaximize().map_err(|e| e.to_string())?;
            Ok(false)
        } else {
            win.maximize().map_err(|e| e.to_string())?;
            Ok(true)
        }
    } else {
        Ok(false)
    }
}

#[cfg(windows)]
fn force_win32_window_focus(win: &tauri::WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    if let Ok(hwnd) = win.hwnd() {
        let raw_hwnd = hwnd.0 as windows_sys::Win32::Foundation::HWND;
        unsafe {
            ShowWindow(raw_hwnd, SW_RESTORE);
            ShowWindow(raw_hwnd, SW_SHOW);
            BringWindowToTop(raw_hwnd);
            SetForegroundWindow(raw_hwnd);
        }
    }
}

#[tauri::command]
fn app_window_focus(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        #[cfg(windows)]
        force_win32_window_focus(&win);
    }
    Ok(())
}

#[tauri::command]
async fn app_window_close(app: tauri::AppHandle) -> Result<(), String> {
    let to_tray = get_config(app.clone()).await.map(|c| c.minimize_to_tray).unwrap_or(false);
    if let Some(win) = app.get_webview_window("main") {
        if to_tray {
            // Keep running in the tray; "Exit VelocityRL" in the tray menu quits.
            win.hide().map_err(|e| e.to_string())?;
        } else {
            win.close().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The app is not a web page: turn off the browser's developer tools, its
/// keyboard shortcuts (print, save, view source, find, reload, zoom) and its
/// own right-click menu in every window.
#[cfg(windows)]
fn lock_down_webview(win: &tauri::WebviewWindow) {
    let _ = win.with_webview(|webview| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Settings3, ICoreWebView2Settings6};
        use windows::core::Interface;
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let Ok(settings) = core.Settings() else { return };
        let _ = settings.SetAreDevToolsEnabled(false);
        let _ = settings.SetAreDefaultContextMenusEnabled(false);
        let _ = settings.SetIsZoomControlEnabled(false);
        let _ = settings.SetIsStatusBarEnabled(false);
        if let Ok(s) = settings.cast::<ICoreWebView2Settings3>() {
            let _ = s.SetAreBrowserAcceleratorKeysEnabled(false);
        }
        if let Ok(s) = settings.cast::<ICoreWebView2Settings6>() {
            let _ = s.SetIsSwipeNavigationEnabled(false);
        }
    });
}

#[cfg(not(windows))]
fn lock_down_webview(_win: &tauri::WebviewWindow) {}

fn create_main_window(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let cfg = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .or_else(|| app.config().app.windows.first())
        .cloned()
        .ok_or("missing window config")?;
    let mut last_err: Option<String> = None;
    for attempt in 1u32..=6 {
        match tauri::WebviewWindowBuilder::from_config(app.handle(), &cfg)?
            .additional_browser_args(&webview2_browser_args())
            .focused(true)
            .on_download(workshop::bakkes_download_interceptor())
            .build()
        {
            Ok(win) => {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
                #[cfg(windows)]
                force_win32_window_focus(&win);
                if attempt > 1 {
                    applog::event(&format!("webview created on attempt {attempt}"));
                }
                return Ok(());
            }
            Err(e) => {
                let msg = e.to_string();
                applog::event(&format!("webview create attempt {attempt}/6 failed: {msg}"));
                last_err = Some(msg);
                std::thread::sleep(std::time::Duration::from_millis(250 * u64::from(attempt)));
            }
        }
    }
    Err(last_err.unwrap_or_else(|| "failed to create webview".into()).into())
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        #[cfg(windows)]
        force_win32_window_focus(&win);
    }
}

/// A `velocityrl://` link: a plugin to install, or a sign-in coming back.
fn handle_link(app: &tauri::AppHandle, link: &str) {
    use tauri::Emitter;
    if marketplace::link_id(link).is_some() {
        marketplace::open_link(link);
    } else if link.contains("velocityrl://") || link.contains("steam_id=") {
        let _ = app.emit("steam-auth-callback", link.to_string());
    }
}

/// A link handed over by the opener. False until the app is ready for it.
pub(crate) fn take_link(link: &str) -> bool {
    let Some(app) = proxy::get_app_handle() else { return false };
    show_main_window(&app);
    handle_link(&app, link);
    true
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[tauri::command]
async fn get_network_events() -> Vec<proxy::NetworkEventEntry> {
    proxy::get_network_event_summaries()
}

#[tauri::command]
async fn get_network_event(id: u64) -> Option<proxy::NetworkEventEntry> {
    proxy::get_network_event(id)
}

#[tauri::command]
fn clear_network_events() {
    proxy::clear_network_events();
    udp_proxy::clear_udp_capture();
}

#[tauri::command]
async fn dump_network_capture(app: tauri::AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || network_dump::dump_network_capture(&app))
        .await.map_err(|e| format!("Capture export failed: {e}"))?
}

#[tauri::command]
fn capture_bunches(_app: tauri::AppHandle) -> Result<String, String> {
    let packets = crate::udp_proxy::get_udp_capture();
    let mut rows = Vec::new();
    for p in packets.iter().filter(|p| p.direction == "C2S") {
        rows.push(serde_json::json!({
            "timestamp": p.timestamp,
            "endpoint": p.endpoint,
            "decrypted": p.decrypted,
            "len": p.payload.len(),
            "hex": p.payload.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        }));
    }
    let dir = crate::psynet::config_dir().join("bunch_captures");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("bunches-{stamp}.json"));
    fs::write(&path, serde_json::to_vec_pretty(&rows).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    applog::event(&format!("capture: wrote {} C2S bunches to {}", rows.len(), path.display()));
    Ok(format!("{} C2S bunches -> {}", rows.len(), path.display()))
}

#[tauri::command]
async fn get_network_status() -> Result<serde_json::Value, String> {
    let cfg = psynet::load_active_spoof_from_disk().unwrap_or_default();
    let udp_port = udp_proxy::get_local_port().unwrap_or(0);
    let broker_port = proxy::broker_port().unwrap_or(0);
    Ok(serde_json::json!({
        "broker_port": broker_port,
        "udp_match_proxy_port": udp_port,
        "proxy_running": proxy::is_proxy_running(),
        "spoof_active": cfg.enabled,
        "name_spoof": cfg.name_spoof.as_ref().map(|n| n.display_name.clone()).unwrap_or_default(),
        "fake_rank_enabled": cfg.fake_ranks.as_ref().map(|s| s.enabled).unwrap_or(false),
        "title_id": cfg.equip_title_id,
        "credits": cfg.credit_spoof,
    }))
}



/// Shared Chromium/WebView2 arguments applied identically to every WebView sharing the User Data Folder.
/// Disables occlusion/background throttling and Efficiency Mode so Alt-Tabbing from games never freezes the UI thread.
pub(crate) fn webview2_browser_args() -> String {
    let mut args = String::from(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,\
         CalculateNativeWinOcclusion,IntensiveWakeUpThrottling,\
         QuickIntensiveWakeUpThrottlingAfterLoading,UseEcoQoSForBackgroundProcess \
         --disable-backgrounding-occluded-windows \
         --disable-renderer-backgrounding \
         --disable-background-timer-throttling",
    );
    if std::env::args().any(|arg| arg == "--software-rendering") {
        args.push_str(" --disable-gpu");
    }
    if let Ok(extra) = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
        let extra = extra.trim();
        if !extra.is_empty() {
            args.push(' ');
            args.push_str(extra);
        }
    }
    args
}

/// Tell the page when its window goes to the tray or is minimized, so it can
/// stop its animations. The webview does not notice a hidden window itself.
fn watch_window_hidden(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        use tauri::{Emitter, Manager};
        let mut last = None;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let Some(win) = app.get_webview_window("main") else { continue };
            let (Ok(visible), Ok(minimized)) = (win.is_visible(), win.is_minimized()) else { continue };
            let hidden = !visible || minimized;
            if last != Some(hidden) {
                last = Some(hidden);
                let _ = app.emit_to("main", "window-hidden", hidden);
            }
        }
    });
}

fn exit_app() -> ! {
    psynet::kill_proxy_on_exit();
    applog::mark_clean_exit();
    std::process::exit(0);
}

/// On the first freeze of a session, save a small minidump (thread stacks) of
/// this process to the logs folder so the blocked call can be identified.
#[cfg(windows)]
fn write_freeze_dump_once() {
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::System::Diagnostics::Debug::{MiniDumpWithThreadInfo, MiniDumpWriteDump};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(dir) = applog::get_logs_dir_path() else { return };
    let path = dir.join(format!("freeze-{}.dmp", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    unsafe {
        let file = CreateFileW(wide.as_ptr(), GENERIC_WRITE, 0, std::ptr::null(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, std::ptr::null_mut());
        if file == INVALID_HANDLE_VALUE {
            return;
        }
        let ok = MiniDumpWriteDump(GetCurrentProcess(), GetCurrentProcessId(), file, MiniDumpWithThreadInfo, std::ptr::null(), std::ptr::null(), std::ptr::null());
        CloseHandle(file);
        applog::event(&format!("watchdog: freeze dump {} ({})", path.display(), if ok != 0 { "saved" } else { "failed" }));
    }
}

#[cfg(not(windows))]
fn write_freeze_dump_once() {}

/// Logs when the window thread, which delivers input and IPC, stops responding.
fn spawn_window_thread_watchdog(app: tauri::AppHandle) {
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
    std::thread::spawn(move || loop {
        std::thread::sleep(LIMIT);
        let (tx, rx) = std::sync::mpsc::channel();
        let asked = std::time::Instant::now();
        if app.run_on_main_thread(move || { let _ = tx.send(()); }).is_err() {
            break;
        }
        if rx.recv_timeout(LIMIT).is_err() {
            applog::event("watchdog: window thread not responding for 5s");
            #[cfg(windows)]
            for what in freeze_trace::describe() {
                applog::event(&format!("watchdog: {what}"));
            }
            write_freeze_dump_once();
            if rx.recv().is_err() {
                break;
            }
            applog::event(&format!(
                "watchdog: window thread responded after {}s",
                asked.elapsed().as_secs()
            ));
        }
    });
}

pub fn run() {
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }

    jobobject::init_job_object();

    tauri::Builder::default()

        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            applog::event(&format!("single-instance: argv={:?}", argv));

            if argv.iter().any(|a| a == "--kill" || a == "-k" || a == "--exit" || a == "--quit") {
                applog::event("single-instance: terminate request received — exiting");
                exit_app();
            }

            show_main_window(app);
            argv.iter().for_each(|arg| handle_link(app, arg));
        }))
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Info)
                .filter(|metadata| {

                    !metadata
                        .target()
                        .starts_with("tokio_tungstenite")
                        && !metadata.target().starts_with("tungstenite")
                        && !metadata.target().starts_with("rustls")
                })
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                        file_name: Some("velocityrl".into()),
                    }),
                ])
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(5))
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(psynet::PsyNetState::default())
        .setup(|app| {
            // setup runs on the window thread, which is the one to watch
            #[cfg(windows)]
            freeze_trace::install();
            save_backup::start();
            spawn_window_thread_watchdog(app.handle().clone());
            crate::proxy::set_app_handle(app.handle().clone());
            tauri::async_runtime::spawn(marketplace::listen_for_site());
            std::thread::spawn(|| {
                #[cfg(windows)]
                marketplace::register_links();
            });
            std::env::args().skip(1).for_each(|arg| marketplace::open_link(&arg));
            let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
            let dir = applog::init(app.handle());
            perform_startup_cache_maintenance(app.handle());
            if let Some(config) = app_config_dir_of(app.handle()) {
                std::thread::spawn(move || proxy_plugins::load(&config.join("plugins").join("proxy")));
            }
            // Sometimes the config/avatar cache is not readable in the first
            // few milliseconds of setup. Retry once shortly after startup.
            let _ = avatar::load_authenticated_steam_user_from_disk();
            let retry_handle = app.handle().clone();
            if !avatar::ensure_cached_avatar_applied(app.handle()) {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    avatar::ensure_cached_avatar_applied(&retry_handle);
                });
            }
            let (_data_dir, _) = get_catalog_dirs(app.handle());
            tauri::async_runtime::spawn(psynet::prepare_startup_environment());

            if let Ok(exe) = std::env::current_exe() {
                let pid = std::process::id();
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    const CREATE_NO_WINDOW: u32 = 0x08000000;
                    let _ = std::process::Command::new(&exe)
                        .args(["--watchdog", &pid.to_string()])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                }
                #[cfg(not(windows))]
                {
                    let _ = std::process::Command::new(&exe)
                        .args(["--watchdog", &pid.to_string()])
                        .spawn();
                }
            }

            let _ = ctrlc::set_handler(move || {
                crate::proxy::stop_native_proxy(true);
                psynet::set_system_proxy_enabled(false);
                let _ = psynet::revert_config_hosts();
                applog::mark_clean_exit();
                std::process::exit(0);
            });

            let orig_panic_hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                crate::proxy::stop_native_proxy(true);
                psynet::set_system_proxy_enabled(false);
                let _ = psynet::revert_config_hosts();
                orig_panic_hook(info);
            }));

            create_main_window(app)?;
            if let Some(main) = app.get_webview_window("main") {
                lock_down_webview(&main);
            }

            // The Spotify player is pre-created hidden here. The
            // buttons then only show/hide an existing webview, because creating
            // a webview at runtime from a command can fail silently on some
            // WebView2 installs.
            //
            // WebView2 requires every webview that shares the user data folder
            // to use the same environment options (otherwise creation fails with
            // 0x8007139F and Tauri silently returns Ok). The main window passes
            // `webview2_browser_args()`, so pass the identical string here.
            if app.get_webview_window(spotify::WINDOW).is_none() {
                match tauri::WebviewWindowBuilder::new(
                    app.handle(),
                    spotify::WINDOW,
                    tauri::WebviewUrl::App("spotify.html".into()),
                )
                .title("Spotify")
                .inner_size(spotify::SIZE.0, spotify::SIZE.1)
                .min_inner_size(220.0, 64.0)
                .max_inner_size(640.0, 184.0)
                .resizable(true)
                                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .focused(false)
                .devtools(false)
                .additional_browser_args(&webview2_browser_args())
                .build()
                {
                    Ok(win) => {
                        lock_down_webview(&win);
                        spotify::round_corners(&win);
                        applog::event("spotify: pre-created player window");
                    }
                    Err(e) => applog::event(&format!("spotify: pre-create failed: {e}")),
                }
            }

            psynet::load_proxy_dir_override(app.handle());
            psynet::cleanup_stale_state_files();
            let app_handle = app.handle().clone();

            let _ = psynet::merge_palette_spoof(load_integrity(app.handle()).palette_active);
            // API synchronization is requested asynchronously by the frontend.

            applog::event(&format!(
                "app setup complete; build {} (v{}, hash {}) logs at {}",
                env!("VRL_BUILD_NUMBER"),
                env!("CARGO_PKG_VERSION"),
                env!("VRL_BUILD_HASH"),
                dir.display()
            ));

            vanilla::init_from_config(app.handle());
            let ttl_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await; // brief delay after boot
                maybe_refresh_catalog_by_ttl(ttl_app.clone()).await;

                // Periodic game update & features check loop (runs every 5 minutes)
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(300)).await;
                    let _ = features::get_features(ttl_app.clone()).await;
                }
            });
            std::thread::spawn(|| {
                tauri::async_runtime::spawn(async {
                    psynet::prepare_startup_environment().await;
                    let _ = psynet::clear_rocket_league_cache();
                    if crate::proxy::is_proxy_running() {
                        applog::event("psynet: proxy already running at boot");
                        return;
                    }
                    if let Some(pid) = crate::winprobe::loopback_443_owner() {
                        if pid != std::process::id() {
                            let name = crate::winprobe::process_name(pid).unwrap_or_else(|| "unknown".to_string());
                            if name.eq_ignore_ascii_case("velocity-rl.exe")
                                || name.eq_ignore_ascii_case("velocityrl.exe")
                                || name.eq_ignore_ascii_case("velocity-rl")
                                || name.eq_ignore_ascii_case("velocityrl")
                                || name.eq_ignore_ascii_case("psynet_proxy.exe")
                                || name.eq_ignore_ascii_case("mitmproxy.exe")
                            {
                                applog::event(&format!(
                                    "psynet: boot terminating stale process ({name}, PID {pid}) on :443"
                                ));
                                crate::winprobe::terminate_process(pid);
                                tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                            }
                        }
                    }
                    psynet::clean_system_proxy();
                    let active_cfg = psynet::load_active_spoof_from_disk();
                    if let Some(ref cfg) = active_cfg {
                        crate::proxy::set_spoof_config(cfg.clone()).await;
                    }
                    psynet::ensure_wininet_revocation_disabled();
                    psynet::install_user_ca_direct();
                    match crate::proxy::start_native_proxy().await {
                        Ok(()) => {
                            applog::event("psynet: native proxy auto-started on port 443");
                            if let Some(cfg) = &active_cfg {
                                if cfg.name_spoof.as_ref().map(|n| n.enabled).unwrap_or(false) {
                                    psynet::set_system_proxy_enabled(true);
                                }
                            }
                        }
                        Err(e) => {
                            applog::event(&format!("psynet: proxy auto-start failed: {e}"));
                            psynet::clean_system_proxy();
                            let _ = psynet::revert_config_hosts();
                            return;
                        }
                    }
                    match crate::proxy::start_ws_broker().await {
                        Ok(port) => applog::event(&format!(
                            "psynet: WS broker auto-started on 127.0.0.1:{port}"
                        )),
                        Err(e) => {
                            applog::event(&format!(
                                "psynet: WS broker auto-start failed — stopping proxy: {e}"
                            ));
                            crate::proxy::stop_native_proxy(true);
                            let _ = psynet::revert_config_hosts();
                            return;
                        }
                    }
                    if let Err(e) = crate::proxy::verify_proxy_loopback_health().await {
                        applog::event(&format!(
                            "psynet: boot loopback health probe failed — stopping proxy: {e}"
                        ));
                        crate::proxy::stop_native_proxy(true);
                        let _ = psynet::revert_config_hosts();
                        return;
                    }
                    match psynet::ensure_config_hosts() {
                        Ok(true) => {
                            applog::event("psynet: boot hosts already set (config.psynet.gg)")
                        }
                        Ok(false) => applog::event("psynet: boot hosts added config.psynet.gg"),
                        Err(e) => {
                            applog::event(&format!(
                                "psynet: boot hosts failed after listen — stopping proxy: {e}"
                            ));
                            crate::proxy::stop_native_proxy(true);
                            let _ = psynet::revert_config_hosts();
                            return;
                        }
                    }
                    let health = psynet::verify_config_psynet_live().await;
                    if !health.ok {
                    }
                });
            });

            let tray_icon = app_handle
                .default_window_icon()
                .cloned()
                .or_else(|| {
                    Some(tauri::include_image!("icons/32x32.png"))
                });

            if let Some(icon) = tray_icon {
                if let (Ok(show_item), Ok(quit_item)) = (
                    tauri::menu::MenuItemBuilder::with_id("show", "Show VelocityRL").build(&app_handle),
                    tauri::menu::MenuItemBuilder::with_id("quit", "Exit VelocityRL").build(&app_handle),
                ) {
                    if let Ok(menu) = tauri::menu::MenuBuilder::new(&app_handle).items(&[&show_item, &quit_item]).build() {
                        let _ = tauri::tray::TrayIconBuilder::new()
                            .icon(icon)
                            .tooltip("VelocityRL")
                            .menu(&menu)
                            .show_menu_on_left_click(false)
                            .on_menu_event(|app, event| {
                                match event.id().as_ref() {
                                    "show" => {
                                        if let Some(w) = app.get_webview_window("main") {
                                            let _ = w.show();
                                            let _ = w.unminimize();
                                            let _ = w.set_focus();
                                        }
                                    }
                                    "quit" => {
                                        if let Some(w) = app.get_webview_window("main") {
                                            let _ = w.hide();
                                        }
                                        exit_app();
                                    }
                                    _ => {}
                                }
                            })
                            .on_tray_icon_event(|tray, event| {
                                if let tauri::tray::TrayIconEvent::Click {
                                    button: tauri::tray::MouseButton::Left,
                                    button_state: tauri::tray::MouseButtonState::Up,
                                    ..
                                } = event {
                                    let app = tray.app_handle();
                                    if let Some(w) = app.get_webview_window("main") {
                                        let _ = w.show();
                                        let _ = w.unminimize();
                                        let _ = w.set_focus();
                                    }
                                }
                            })
                            .build(&app_handle);
                    }
                }
            }

            watch_window_hidden(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                tauri::WindowEvent::Focused(focused) if window.label() == "main" => {
                    applog::event(&format!("window: focused={focused}"));
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    if window.label() == "main" {
                        let app_h = window.app_handle().clone();
                        let min_to_tray = tauri::async_runtime::block_on(async move {
                            get_config(app_h).await.map(|c| c.minimize_to_tray).unwrap_or(false)
                        });
                        if min_to_tray {
                            api.prevent_close();
                            let _ = window.hide();
                        } else {
                            applog::event("exit: main window close requested — terminating application");
                            // Gone at once; the cleanup below can take a while.
                            let _ = window.hide();
                            exit_app();
                        }
                    }
                }
                tauri::WindowEvent::Destroyed => {
                    if window.label() == "main" {
                        exit_app();
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_rlim_cfg,
            get_sfx_status,
            set_sfx,
            clear_sfx,
            test_sfx,
            get_name_anonymizer,
            set_name_anonymizer,
            custom_images::import_custom_packs,
            custom_images::list_custom_library,
            custom_images::apply_custom_pack,
            custom_images::delete_custom_pack,
            custom_images::clear_custom_image,
            set_rlim_cfg,
            app_window_focus,
            app_window_minimize,
            app_window_toggle_maximize,
            app_window_close,
            get_items,
            force_refresh_catalog,
            get_config,
            save_config,
            get_launch_on_startup,
            set_launch_on_startup,
            get_backups,
            apply_swap,
            spawn_item,
            spawn_items_batch,
            spawn_titles,
            spawn_drops,
            clear_spawned_drops,
            make_savedata,
            reswap_all,
            restore_backups,
            restore_single_backup,
            check_integrity,
            ensure_game_patches,
            force_redownload_prepatched_upks,
            load_locale,
            revert_game_patches,
            get_game_patch_status,
            acknowledge_repair,
            get_palette_status,
            apply_rich_palette,
            restore_rich_palette,
            report_diagnostic,
            check_for_updates,
            get_build_info,
            install_update,
            get_swaps,
            delete_swap,
            presets::get_presets,
            presets::save_preset,
            presets::delete_preset,
            presets::apply_preset,
            clear_spawned_items,
            presets::export_preset_code,
            presets::import_preset_code,
            presets::peek_preset_code,
            presets::preset_download_missing_maps,
            presets::random_swap_plan,
            presets::apply_swap_plan,
            presets::get_swap_history,
            presets::clear_swap_history,
            detect_game_dir,
            validate_game_dir,
            applog::append_launch_log,
            presence::get_presence_config,
            presence::set_presence_config,
            spotify::spotify_now_playing,
            spotify::spotify_art,
            spotify::spotify_control,
            spotify::spotify_open_window,
            spotify::spotify_close_window,
            weather::weather_list,
            merge::merge_list,
            loadout_code::loadout_code_decode,
            fake_friends::fake_friends_list,
            fake_friends::fake_friends_add,
            fake_friends::fake_friends_update,
            fake_friends::fake_friends_remove,
            loadout_code::loadout_presets_import,
            presets_file::presets_file_pick,
            proxy_plugins::proxy_plugins_list,
            plugins::plugins_installed,
            plugins::plugins_script,
            plugins::plugins_open_folder,
            plugins::plugins_published,
            plugins::plugins_install,
            plugins::plugins_uninstall,
            overlay::overlay_enable,
            overlay::overlay_draw,
            overlay::overlay_frames,
            overlay::overlay_page,
            overlay::overlay_send,
            overlay::overlay_pages,
            plugins::plugins_html,
            plugin_build::plugins_apply,
            plugins::plugins_verified,
            plugins::plugins_live,
            proxy_plugins::proxy_plugins_reload,
            merge::merge_set,
            ads::ads_get,
            ads::ads_set_mode,
            ads::ads_set_image,
            ads::ads_clear_image,
            weather::weather_set,
            applog::set_app_locale_logs,
            applog::get_logs_dir,
            applog::get_log_tail,
            applog::open_log_folder,
            psynet::save_psynet_spoof,
            psynet::get_psynet_spoof,
            psynet::get_learned_identity,
            psynet::get_psynet_status,
            psynet::check_config_psynet,
            psynet::ensure_psynet_hosts,
            psynet::start_psynet_proxy,
            psynet::stop_psynet_proxy,
            psynet::restart_psynet_proxy,
            psynet::is_rocket_league_running,
            psynet::clear_rocket_league_cache,
            psynet::get_psynet_config_json,
            psynet::save_psynet_config_json,
            psynet::get_proxy_dir_override,
            psynet::save_proxy_dir,
            psynet::delete_ca_certificates,
            export_diagnostics,
            copy_to_clipboard,
            force_exit,
            open_external_url,
            reset_tagame_for_verify,
            sync_palette_psynet_config,
            apply_tagame_swaps,
            restore_tagame_swaps,
            get_swapper_status,
            get_tagame_swapper_status,
            get_detected_car_body,
            get_custom_decal_config,
            save_custom_decal_config,
            import_decal_json_path,
            import_decal_zip_path,
            upload_decal_package_bytes,
            download_decal_from_url,
            fetch_vgm_mods,
            swap_custom_decal_to_donor,
            apply_custom_decal,
            features::get_features,
            bot_detector::fetch_trn,
            bot_detector::resolve_bot_check,
            bot_detector::log_bot_player,
            bot_detector::get_bot_log,
            bot_detector::bot_check_player,
            bot_detector::get_bot_detect_status,
            bot_detector::set_bot_detect_enabled,
            bot_detector::report_bot,
            bot_detector::arm_bot_test,
            bot_detector::get_bot_test,
            workshop::workshop_get_auth,
            workshop::workshop_get_installed,
            workshop::workshop_install_custom_map,
            workshop::workshop_import_bakkes_zip,
            workshop::workshop_import_local_zip,
            workshop::workshop_install_map_from_url,
            workshop::workshop_get_map_library,
            workshop::workshop_install_from_library,
            workshop::workshop_remove_from_library,
            workshop::workshop_get_map_presets,
            workshop::workshop_save_map_preset,
            workshop::workshop_apply_map_preset,
            workshop::workshop_delete_map_preset,
            workshop::workshop_install_map,
            workshop::workshop_restore,
            workshop::workshop_set_map_thumbnail,
            avatar::get_profile_card_config,
            avatar::save_profile_card_config,
            avatar::get_profile_catalog,
            avatar::fetch_image_from_url,
            avatar::load_avatar_file,
            avatar::apply_custom_avatar_upk,
            avatar::restore_custom_avatar_upk,
            avatar::get_steam_login_url,
            avatar::get_authenticated_steam_user,
            avatar::clear_authenticated_steam_user,
            avatar::get_load_other_pfps,
            avatar::set_load_other_pfps_enabled,
            apply_rlim_modifications,
            get_rlim_config,
            save_rlim_config,
            get_network_events,
            get_network_event,
            clear_network_events,
            dump_network_capture,
            get_spawn_total,
            capture_bunches,
            get_network_status,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            applog::on_run_event(app_handle, &event);
            match event {
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit => {
                    crate::proxy::stop_native_proxy(true);
                    psynet::set_system_proxy_enabled(false);
                    let _ = psynet::revert_config_hosts();
                    crate::spotify::shutdown();
                }
                _ => {}
            }
        });
}
