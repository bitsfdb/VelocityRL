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

static BANNER_4X1: &[u8] = include_bytes!("../assets/ads/4x1.png");
static BANNER_2X1: &[u8] = include_bytes!("../assets/ads/2x1.png");
static BANNER_1X2: &[u8] = include_bytes!("../assets/ads/1x2.png");

const ZONES: [i64; 10] = [101, 102, 201, 202, 203, 401, 402, 403, 404, 405];
/// 2100-01-01: never expires.
const END_TIME: i64 = 4_102_444_800;

fn banner_for_zone(zone: i64) -> &'static [u8] {
    match zone {
        101 | 102 => BANNER_1X2,
        401..=404 => BANNER_4X1,
        _ => BANNER_2X1,
    }
}

/// The PNG for `/rlim/ad/<zone>.png`.
pub fn served_png(path: &str) -> Option<&'static [u8]> {
    let zone = path.strip_prefix("/rlim/ad/")?.split(['.', '?']).next()?.parse::<i64>().ok()?;
    ZONES.contains(&zone).then(|| banner_for_zone(zone))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_each_zone_shape() {
        assert_eq!(served_png("/rlim/ad/401.png").map(|b| b.len()), Some(BANNER_4X1.len()));
        assert_eq!(served_png("/rlim/ad/101.png").map(|b| b.len()), Some(BANNER_1X2.len()));
        assert_eq!(served_png("/rlim/ad/405.png").map(|b| b.len()), Some(BANNER_2X1.len()));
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
