//! Custom car decals and balls, imported from AlphaConsole-style packs.
//!
//! A pack is a JSON file plus images next to it:
//!   car decal: { "<name>": { "BodyID": 4284, "Body": { "Diffuse": "a.png", "Skin": "b.png" },
//!                             "Chassis": { "Diffuse": "", "Masks": "" } } }
//!   ball:      { "<name>": { "Params": { "Diffuse": "ball.png", "Normal": "bump.png" } } }
//! Each image becomes one material texture slot. The app stores them as PNGs and
//! serves them on the local proxy (`/rlim/decal/<hash>/<slot>.png`,
//! `/rlim/ball/<hash>/<slot>.png`); the TAGame hooks download them with the
//! game's image downloader. Settings sent to the game:
//!   RLIM.DecalImg.v1 / RLIM.BallImg.v1   hash of the pack (empty = off)
//!   RLIM.DecalSlots.v1 / RLIM.BallSlots.v1  slots present, e.g. "BD,BS" / "D,N"
//!   RLIM.DecalBody.v1                    body product ID the decal is for ("" = any)

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Largest side kept; packs ship 2048 or 4096 textures.
const MAX_SIZE: u32 = 4096;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Ball,
    Decal,
}

impl Kind {
    fn parse(kind: &str) -> Result<Self, String> {
        match kind {
            "ball" => Ok(Kind::Ball),
            "decal" => Ok(Kind::Decal),
            other => Err(format!("Unknown kind {other:?}")),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Kind::Ball => "ball",
            Kind::Decal => "decal",
        }
    }
    fn hash_key(self) -> &'static str {
        match self {
            Kind::Ball => "RLIM.BallImg.v1",
            Kind::Decal => "RLIM.DecalImg.v1",
        }
    }
    fn slots_key(self) -> &'static str {
        match self {
            Kind::Ball => "RLIM.BallSlots.v1",
            Kind::Decal => "RLIM.DecalSlots.v1",
        }
    }
}

/// Slot code -> (pack section, material parameter). Codes are what the hooks
/// look for in the slots setting and in the image URL.
const DECAL_SLOTS: [(&str, &str, &str); 4] = [
    ("BD", "Body", "Diffuse"),
    ("BS", "Body", "Skin"),
    ("CD", "Chassis", "Diffuse"),
    ("CM", "Chassis", "Masks"),
];
const BALL_SLOTS: [(&str, &str); 3] = [("D", "Diffuse"), ("N", "Normal"), ("M", "Masks")];

fn dir(kind: Kind) -> PathBuf {
    crate::psynet::config_dir().join("custom_images").join(kind.name())
}

/// Decode an image and re-encode it as PNG, shrinking it if a side is over MAX_SIZE.
fn normalize(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut img = image::load_from_memory(raw).map_err(|e| format!("Could not read an image: {e}"))?;
    if img.width() > MAX_SIZE || img.height() > MAX_SIZE {
        img = img.resize(MAX_SIZE, MAX_SIZE, image::imageops::FilterType::Lanczos3);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img.to_rgba8())
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("Could not encode an image: {e}"))?;
    Ok(out.into_inner())
}

/// (slot code, image path) pairs from a pack JSON, plus the decal's body ID.
fn read_pack(kind: Kind, json_path: &Path) -> Result<(String, Vec<(String, PathBuf)>, Option<i64>), String> {
    let text = std::fs::read_to_string(json_path).map_err(|e| format!("Could not read {}: {e}", json_path.display()))?;
    // Some packs start with a stray tab or BOM.
    let text = text.trim_start_matches('\u{feff}').trim();
    let root: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("Not a valid pack file: {e}"))?;
    let (name, entry) = root
        .as_object()
        .and_then(|m| m.iter().next())
        .ok_or("The pack file is empty")?;
    let base = json_path.parent().unwrap_or(Path::new("."));
    let file = |section: Option<&str>, param: &str| -> Option<PathBuf> {
        let obj = match section {
            Some(s) => entry.get(s)?,
            None => entry.get("Params")?,
        };
        let f = obj.get(param)?.as_str()?.trim();
        (!f.is_empty()).then(|| base.join(f))
    };
    let mut slots = Vec::new();
    match kind {
        Kind::Decal => {
            for (code, section, param) in DECAL_SLOTS {
                if let Some(p) = file(Some(section), param) {
                    slots.push((code.to_string(), p));
                }
            }
        }
        Kind::Ball => {
            for (code, param) in BALL_SLOTS {
                if let Some(p) = file(None, param) {
                    slots.push((code.to_string(), p));
                }
            }
        }
    }
    if slots.is_empty() {
        return Err(format!("\"{name}\" has no {} images", kind.name()));
    }
    let body = entry.get("BodyID").and_then(|v| v.as_i64()).filter(|id| *id > 0);
    Ok((name.clone(), slots, body))
}

fn save_slots(kind: Kind, name: &str, slots: Vec<(String, Vec<u8>)>, body: Option<i64>) -> Result<BTreeMap<String, String>, String> {
    let d = dir(kind);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).map_err(|e| format!("Could not create {}: {e}", d.display()))?;
    let mut hasher = Sha256::new();
    let mut codes = Vec::new();
    for (code, png) in &slots {
        std::fs::write(d.join(format!("{code}.png")), png).map_err(|e| format!("Could not save an image: {e}"))?;
        hasher.update(code.as_bytes());
        hasher.update(png);
        codes.push(code.clone());
    }
    std::fs::write(d.join("name.txt"), name).ok();
    let hash: String = hasher.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect();
    let mut changes = BTreeMap::new();
    changes.insert(kind.hash_key().to_string(), hash);
    changes.insert(kind.slots_key().to_string(), codes.join(","));
    if kind == Kind::Decal {
        changes.insert("RLIM.DecalBody.v1".to_string(), body.map(|b| b.to_string()).unwrap_or_default());
    }
    crate::rlim_cfg::save(&changes)
}

/// The PNG for `/rlim/<kind>/<hash>/<slot>.png`.
pub fn served_png(path: &str) -> Option<Vec<u8>> {
    let rest = path.strip_prefix("/rlim/")?;
    let mut parts = rest.split('/');
    let kind = Kind::parse(parts.next()?).ok()?;
    let _hash = parts.next()?;
    let slot = parts.next()?.split(['.', '?']).next()?;
    let known = match kind {
        Kind::Decal => DECAL_SLOTS.iter().any(|(c, _, _)| *c == slot),
        Kind::Ball => BALL_SLOTS.iter().any(|(c, _)| *c == slot),
    };
    if !known {
        return None;
    }
    std::fs::read(dir(kind).join(format!("{slot}.png"))).ok()
}

/// Import a pack: `path` is its .json file.
#[tauri::command]
pub fn import_custom_pack(kind: String, path: String) -> Result<BTreeMap<String, String>, String> {
    let kind = Kind::parse(&kind)?;
    let (name, files, body) = read_pack(kind, Path::new(&path))?;
    let mut slots = Vec::new();
    for (code, file) in files {
        let raw = std::fs::read(&file).map_err(|e| format!("Missing image {}: {e}", file.display()))?;
        slots.push((code, normalize(&raw)?));
    }
    crate::applog::event(&format!("custom_images: imported {} pack \"{name}\" ({} images)", kind.name(), slots.len()));
    save_slots(kind, &name, slots, body)
}

/// A single picture as the ball (its Diffuse slot).
#[tauri::command]
pub fn set_custom_ball_image(path: String) -> Result<BTreeMap<String, String>, String> {
    let raw = std::fs::read(&path).map_err(|e| format!("Could not read {path}: {e}"))?;
    let name = Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    save_slots(Kind::Ball, &name, vec![("D".to_string(), normalize(&raw)?)], None)
}

#[tauri::command]
pub fn clear_custom_image(kind: String) -> Result<BTreeMap<String, String>, String> {
    let kind = Kind::parse(&kind)?;
    let _ = std::fs::remove_dir_all(dir(kind));
    let mut changes = BTreeMap::new();
    changes.insert(kind.hash_key().to_string(), String::new());
    changes.insert(kind.slots_key().to_string(), String::new());
    if kind == Kind::Decal {
        changes.insert("RLIM.DecalBody.v1".to_string(), String::new());
    }
    crate::rlim_cfg::save(&changes)
}

#[derive(Serialize)]
pub struct CustomImageInfo {
    name: String,
    /// Data URL of the main (diffuse) image, for the preview.
    preview: Option<String>,
    slots: Vec<String>,
}

#[tauri::command]
pub fn get_custom_images() -> BTreeMap<String, CustomImageInfo> {
    let mut out = BTreeMap::new();
    for kind in [Kind::Ball, Kind::Decal] {
        let d = dir(kind);
        let Ok(name) = std::fs::read_to_string(d.join("name.txt")) else { continue };
        let codes: Vec<String> = match kind {
            Kind::Decal => DECAL_SLOTS.iter().map(|(c, _, _)| c.to_string()).collect(),
            Kind::Ball => BALL_SLOTS.iter().map(|(c, _)| c.to_string()).collect(),
        };
        let slots: Vec<String> = codes.into_iter().filter(|c| d.join(format!("{c}.png")).is_file()).collect();
        let main = if kind == Kind::Decal { "BD" } else { "D" };
        let preview = std::fs::read(d.join(format!("{main}.png"))).ok().map(|png| {
            format!("data:image/png;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &png))
        });
        out.insert(kind.name().to_string(), CustomImageInfo { name, preview, slots });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vrl_pack_test_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_decal_pack_with_leading_tab() {
        let d = tmp("decal");
        std::fs::write(d.join("p.json"), "\t{\n \"Fennec - Printstream\": { \"BodyID\": 4284, \"SkinID\": 0,\n \"Chassis\": {\"Masks\": \"\", \"Diffuse\": \"\"},\n \"Body\": {\"Diffuse\": \"d.png\", \"Skin\": \"s.png\"} } }").unwrap();
        let (name, slots, body) = read_pack(Kind::Decal, &d.join("p.json")).unwrap();
        assert_eq!(name, "Fennec - Printstream");
        assert_eq!(body, Some(4284));
        let codes: Vec<&str> = slots.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(codes, ["BD", "BS"]);
    }

    #[test]
    fn reads_ball_pack() {
        let d = tmp("ball");
        std::fs::write(d.join("b.json"), r#"{ "DIG 2026 Ball": { "Group": "", "Params": { "Diffuse": "b.png", "Normal": "n.png" } } }"#).unwrap();
        let (_, slots, body) = read_pack(Kind::Ball, &d.join("b.json")).unwrap();
        let codes: Vec<&str> = slots.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(codes, ["D", "N"]);
        assert_eq!(body, None);
    }

    #[test]
    fn serves_only_known_slots() {
        assert!(served_png("/rlim/decal/abc/XX.png").is_none());
        assert!(served_png("/rlim/other/abc/D.png").is_none());
    }
}
