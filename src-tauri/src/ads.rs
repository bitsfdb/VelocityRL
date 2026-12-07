/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! VelocityRL banners on the stadium billboards.
//!
//! Rocket League asks PsyNet for ads with `Ads/Get` and gets a list of
//! `{ URL, ZoneID, UTCEndTime }`. It downloads each URL and puts the image on
//! the billboards of that zone (material parameter `AdTexture`). The proxy
//! answers `Ads/Get` with every known zone pointing at banners it serves itself
//! (`/rlim/ad/<zone>.png`), so only the local player sees them.
//!
//! Zones (AdManager_TA.BillboardZoneMapping): 401-404 are 4:1 strips, 201-202
//! 2:1, 101-102 1:2; 203, 404 and 405 are the Champions Field screens.
//!
//! Settings (`ads.json`): "velocityrl" (default) shows the bundled banners,
//! "custom" the player's own image per shape (bundled ones for shapes left
//! empty), "off" leaves the game's own ads alone.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

static BANNER_4X1: &[u8] = include_bytes!("../assets/ads/4x1.png");
static BANNER_2X1: &[u8] = include_bytes!("../assets/ads/2x1.png");
static BANNER_1X2: &[u8] = include_bytes!("../assets/ads/1x2.png");

const ZONES: [i64; 10] = [101, 102, 201, 202, 203, 401, 402, 403, 404, 405];
/// 2100-01-01: never expires.
const END_TIME: i64 = 4_102_444_800;

/// Banner shapes: (id, bundled image, size the game shows it at).
const SHAPES: [(&str, &[u8], (u32, u32)); 3] = [
    ("4x1", BANNER_4X1, (2048, 512)),
    ("2x1", BANNER_2X1, (1024, 512)),
    ("1x2", BANNER_1X2, (512, 1024)),
];

fn shape_for_zone(zone: i64) -> &'static str {
    match zone {
        101 | 102 => "1x2",
        401..=404 => "4x1",
        _ => "2x1",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdsConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
}

fn default_mode() -> String {
    "velocityrl".into()
}

impl Default for AdsConfig {
    fn default() -> Self {
        AdsConfig { mode: default_mode() }
    }
}

fn dir() -> PathBuf {
    crate::psynet::config_dir().join("ads")
}

pub fn load() -> AdsConfig {
    std::fs::read_to_string(crate::psynet::config_dir().join("ads.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn custom_png(shape: &str) -> Option<Vec<u8>> {
    std::fs::read(dir().join(format!("{shape}.png"))).ok()
}

/// The PNG for `/rlim/ad/<zone>.png`.
pub fn served_png(path: &str) -> Option<Vec<u8>> {
    let zone = path.strip_prefix("/rlim/ad/")?.split(['.', '?']).next()?.parse::<i64>().ok()?;
    if !ZONES.contains(&zone) {
        return None;
    }
    let shape = shape_for_zone(zone);
    let custom = if load().mode == "custom" { custom_png(shape) } else { None };
    custom.or_else(|| SHAPES.iter().find(|(id, _, _)| *id == shape).map(|(_, b, _)| b.to_vec()))
}

/// Whether `Ads/Get` replies should get our banners.
pub fn enabled() -> bool {
    load().mode != "off"
}

fn ad_list() -> serde_json::Value {
    serde_json::Value::Array(
        ZONES
            .iter()
            .map(|z| {
                serde_json::json!({
                    "URL": format!("http://127.0.0.1:15759/rlim/ad/{z}.png"),
                    "ZoneID": z,
                    "UTCEndTime": END_TIME,
                })
            })
            .collect(),
    )
}

/// Replace the ads in an `Ads/Get` reply body with ours. Keeps the rest of the
/// reply; builds a fresh one if the original isn't JSON.
pub fn patch_reply(body: &[u8]) -> Vec<u8> {
    let mut root: serde_json::Value = serde_json::from_slice(body).unwrap_or_else(|_| serde_json::json!({}));
    if !root.is_object() {
        root = serde_json::json!({});
    }
    let obj = root.as_object_mut().expect("object");
    obj.remove("Error");
    let result = obj.entry("Result").or_insert_with(|| serde_json::json!({}));
    if !result.is_object() {
        *result = serde_json::json!({});
    }
    result.as_object_mut().expect("object").insert("Ads".into(), ad_list());
    serde_json::to_vec(&root).unwrap_or_default()
}

#[derive(Serialize)]
pub struct AdsState {
    mode: String,
    /// shape -> data URL of the image the billboards show for it
    images: std::collections::BTreeMap<String, String>,
    custom: Vec<String>,
}

fn data_url(png: &[u8]) -> String {
    use base64::Engine;
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

#[tauri::command]
pub fn ads_get() -> AdsState {
    let cfg = load();
    let mut images = std::collections::BTreeMap::new();
    let mut custom = Vec::new();
    for (shape, bundled, _) in SHAPES {
        let own = custom_png(shape);
        if own.is_some() {
            custom.push(shape.to_string());
        }
        images.insert(shape.to_string(), data_url(own.as_deref().unwrap_or(bundled)));
    }
    AdsState { mode: cfg.mode, images, custom }
}

#[tauri::command]
pub fn ads_set_mode(mode: String) -> Result<AdsState, String> {
    if !matches!(mode.as_str(), "velocityrl" | "custom" | "off") {
        return Err("Unknown banner mode".into());
    }
    let json = serde_json::to_string_pretty(&AdsConfig { mode }).map_err(|e| e.to_string())?;
    std::fs::write(crate::psynet::config_dir().join("ads.json"), json).map_err(|e| e.to_string())?;
    Ok(ads_get())
}

/// Use an image for one banner shape, resized to fit the billboard.
#[tauri::command]
pub fn ads_set_image(shape: String, path: String) -> Result<AdsState, String> {
    let (_, _, (w, h)) = *SHAPES.iter().find(|(id, _, _)| *id == shape).ok_or("Unknown banner shape")?;
    let img = image::open(&path).map_err(|e| format!("Could not read that image: {e}"))?;
    let img = img.resize_to_fill(w, h, image::imageops::FilterType::Lanczos3);
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    img.save_with_format(dir().join(format!("{shape}.png")), image::ImageFormat::Png)
        .map_err(|e| format!("Could not save the banner: {e}"))?;
    ads_set_mode("custom".into())
}

#[tauri::command]
pub fn ads_clear_image(shape: String) -> Result<AdsState, String> {
    let _ = std::fs::remove_file(dir().join(format!("{shape}.png")));
    Ok(ads_get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_each_zone_shape() {
        assert_eq!(shape_for_zone(401), "4x1");
        assert_eq!(shape_for_zone(101), "1x2");
        assert_eq!(shape_for_zone(405), "2x1");
        assert!(served_png("/rlim/ad/999.png").is_none());
    }

    #[test]
    fn replaces_ads_and_keeps_reply() {
        let out = patch_reply(br#"{"Result":{"Ads":[],"Other":1}}"#);
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["Result"]["Ads"].as_array().unwrap().len(), ZONES.len());
        assert_eq!(v["Result"]["Other"], 1);
        assert_eq!(v["Result"]["Ads"][0]["ZoneID"], 101);
        let fresh: serde_json::Value = serde_json::from_slice(&patch_reply(b"not json")).unwrap();
        assert!(fresh["Result"]["Ads"].is_array());
    }
}
