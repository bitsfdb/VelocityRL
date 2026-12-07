/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Custom car decals and balls from AlphaConsole-style packs, with a library.
//!
//! A pack is a JSON file plus the images it names (next to it, or in a zip):
//!   car decal: { "<name>": { "BodyID": 4284, "Body": { "Diffuse": "a.png", "Skin": "b.png" },
//!                             "Chassis": { "Diffuse": "", "Masks": "" } } }
//!   ball:      { "<name>": { "Params": { "Diffuse": "ball.png", "Normal": "bump.png" } } }
//!   boost:     { "<name>": { "Boost": { "Background": "bg.png", "Fill": "fill.png",
//!                             "Tint": "tint.png", "Glow": "glow.png" } } }
//!              (or the same keys directly under the name)
//! Importing checks the format and copies valid packs into the library
//! (`custom_images/library/<id>/`). Applying a pack copies its images to the
//! active slot (`custom_images/<kind>/`), which the local proxy serves to the
//! game hooks (`/rlim/<kind>/<hash>/<slot>.png`). Settings sent to the game:
//!   RLIM.DecalImg.v1 / RLIM.BallImg.v1 / RLIM.BoostImg.v1      hash of the active pack (empty = off)
//!   RLIM.DecalSlots.v1 / RLIM.BallSlots.v1 / RLIM.BoostSlots.v1  slots present, e.g. "BD,BS" / "D,N" / "BG,FL"
//!   RLIM.DecalBody.v1                       body product ID the decal is for

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest side kept; packs ship 2048 or 4096 textures.
const MAX_SIZE: u32 = 4096;
const THUMB_SIZE: u32 = 256;
/// Refuse absurd inputs (zip bombs, huge files).
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Ball,
    Decal,
    Boost,
    Score,
}

impl Kind {
    fn parse(kind: &str) -> Result<Self, String> {
        match kind {
            "ball" => Ok(Kind::Ball),
            "decal" => Ok(Kind::Decal),
            "boost" => Ok(Kind::Boost),
            "score" => Ok(Kind::Score),
            other => Err(format!("Unknown kind {other:?}")),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Kind::Ball => "ball",
            Kind::Decal => "decal",
            Kind::Boost => "boost",
            Kind::Score => "score",
        }
    }
    fn hash_key(self) -> &'static str {
        match self {
            Kind::Ball => "RLIM.BallImg.v1",
            Kind::Decal => "RLIM.DecalImg.v1",
            Kind::Boost => "RLIM.BoostImg.v1",
            Kind::Score => "RLIM.ScoreImg.v1",
        }
    }
    fn slots_key(self) -> &'static str {
        match self {
            Kind::Ball => "RLIM.BallSlots.v1",
            Kind::Decal => "RLIM.DecalSlots.v1",
            Kind::Boost => "RLIM.BoostSlots.v1",
            Kind::Score => "RLIM.ScoreSlots.v1",
        }
    }
    fn main_slot(self) -> &'static str {
        match self {
            Kind::Ball => "D",
            Kind::Decal => "BD",
            Kind::Boost => "BG",
            Kind::Score => "TB",
        }
    }
}

/// Slot code -> (pack section, material parameter).
const DECAL_SLOTS: [(&str, &str, &str); 4] = [
    ("BD", "Body", "Diffuse"),
    ("BS", "Body", "Skin"),
    ("CD", "Chassis", "Diffuse"),
    ("CM", "Chassis", "Masks"),
];
const BALL_SLOTS: [(&str, &str); 3] = [("D", "Diffuse"), ("N", "Normal"), ("M", "Masks")];
/// Slot code -> pack key; each replaces one of the boost meter's HUD textures.
const BOOST_SLOTS: [(&str, &str); 4] = [("BG", "Background"), ("FL", "Fill"), ("TP", "Tint"), ("GL", "Glow")];
/// Slot code -> pack key; each replaces one image of the top time and score bar.
const SCORE_SLOTS: [(&str, &str); 5] = [("TB", "Timer"), ("TC", "Caption"), ("SB", "Team"), ("SD", "Divider"), ("SG", "Glow")];

fn root() -> PathBuf {
    crate::psynet::config_dir().join("custom_images")
}
fn active_dir(kind: Kind) -> PathBuf {
    root().join(kind.name())
}
fn library_dir() -> PathBuf {
    root().join("library")
}

/// One pack read from a JSON entry: slot code -> file name (relative to the JSON).
struct PackDef {
    name: String,
    kind: Kind,
    body: Option<i64>,
    files: Vec<(String, String)>,
}

/// Every pack entry in a pack JSON. Entries that aren't decals or balls are
/// skipped; an entry is a decal if it has Body/Chassis, a ball if it has Params.
fn parse_pack_json(text: &str) -> Result<Vec<PackDef>, String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    let root: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let obj = root.as_object().ok_or("not a pack file (expected an object of packs)")?;
    let mut out = Vec::new();
    for (name, entry) in obj {
        let get = |section: &str, param: &str| -> Option<String> {
            let f = entry.get(section)?.get(param)?.as_str()?.trim();
            (!f.is_empty()).then(|| f.to_string())
        };
        let (kind, files) = if entry.get("Body").is_some() || entry.get("Chassis").is_some() {
            let files = DECAL_SLOTS
                .iter()
                .filter_map(|(code, section, param)| get(section, param).map(|f| (code.to_string(), f)))
                .collect::<Vec<_>>();
            (Kind::Decal, files)
        } else if entry.get("Scoreboard").is_some() {
            let files = SCORE_SLOTS
                .iter()
                .filter_map(|(code, param)| get("Scoreboard", param).map(|f| (code.to_string(), f)))
                .collect::<Vec<_>>();
            (Kind::Score, files)
        } else if entry.get("Boost").is_some() || BOOST_SLOTS.iter().any(|(_, k)| entry.get(*k).is_some()) {
            let flat = |param: &str| -> Option<String> {
                let f = entry.get(param)?.as_str()?.trim();
                (!f.is_empty()).then(|| f.to_string())
            };
            let files = BOOST_SLOTS
                .iter()
                .filter_map(|(code, param)| get("Boost", param).or_else(|| flat(param)).map(|f| (code.to_string(), f)))
                .collect::<Vec<_>>();
            (Kind::Boost, files)
        } else if entry.get("Params").is_some() {
            let files = BALL_SLOTS
                .iter()
                .filter_map(|(code, param)| get("Params", param).map(|f| (code.to_string(), f)))
                .collect::<Vec<_>>();
            (Kind::Ball, files)
        } else {
            continue;
        };
        if files.is_empty() {
            continue;
        }
        let body = entry.get("BodyID").and_then(|v| v.as_i64()).filter(|id| *id > 0);
        out.push(PackDef { name: name.clone(), kind, body, files });
    }
    if out.is_empty() {
        return Err("no decal, ball or boost meter packs in it".into());
    }
    Ok(out)
}

/// Decode an image and re-encode it as PNG, shrinking it if a side is over MAX_SIZE.
fn normalize(raw: &[u8]) -> Result<image::DynamicImage, String> {
    let mut img = image::load_from_memory(raw).map_err(|e| format!("unreadable image: {e}"))?;
    if img.width() > MAX_SIZE || img.height() > MAX_SIZE {
        img = img.resize(MAX_SIZE, MAX_SIZE, image::imageops::FilterType::Lanczos3);
    }
    Ok(img)
}

fn png_bytes(img: &image::DynamicImage) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img.to_rgba8())
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("could not encode an image: {e}"))?;
    Ok(out.into_inner())
}

#[derive(Serialize, Deserialize, Clone)]
pub struct LibraryEntry {
    id: String,
    kind: Kind,
    name: String,
    body: Option<i64>,
    slots: Vec<String>,
    imported_at: String,
}

/// Save a validated pack into the library. Returns its entry.
fn store_pack(def: &PackDef, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<LibraryEntry, String> {
    let mut images = Vec::new();
    for (code, file) in &def.files {
        let raw = read(file).ok_or_else(|| format!("missing image {file}"))?;
        images.push((code.clone(), normalize(&raw)?));
    }
    let mut hasher = Sha256::new();
    hasher.update(def.name.as_bytes());
    let mut pngs = Vec::new();
    for (code, img) in &images {
        let png = png_bytes(img)?;
        hasher.update(code.as_bytes());
        hasher.update(&png);
        pngs.push((code.clone(), png));
    }
    let id: String = hasher.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect();
    let dir = library_dir().join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    for (code, png) in &pngs {
        std::fs::write(dir.join(format!("{code}.png")), png).map_err(|e| format!("could not save an image: {e}"))?;
    }
    if let Some((_, main)) = images.iter().find(|(c, _)| c == def.kind.main_slot()).or(images.first()) {
        let thumb = main.thumbnail(THUMB_SIZE, THUMB_SIZE);
        std::fs::write(dir.join("thumb.png"), png_bytes(&thumb)?).ok();
    }
    let entry = LibraryEntry {
        id: id.clone(),
        kind: def.kind,
        name: def.name.clone(),
        body: def.body,
        slots: pngs.iter().map(|(c, _)| c.clone()).collect(),
        imported_at: chrono::Utc::now().to_rfc3339(),
    };
    std::fs::write(dir.join("meta.json"), serde_json::to_string_pretty(&entry).unwrap_or_default())
        .map_err(|e| format!("could not save the pack: {e}"))?;
    Ok(entry)
}

/// Case-insensitive, slash-normalized key for files inside a zip.
fn zip_key(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches("./").to_ascii_lowercase()
}

#[derive(Serialize)]
pub struct ImportResult {
    imported: Vec<LibraryEntry>,
    /// "<pack or file>: <reason>" for everything that was skipped.
    skipped: Vec<String>,
}

fn import_zip_file(path: &Path, result: &mut ImportResult) -> Result<(), String> {
    let file = std::fs::File::open(path).map_err(|e| format!("could not open {}: {e}", path.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("not a valid zip: {e}"))?;
    // Read everything small enough into memory, keyed case-insensitively.
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| format!("broken zip entry: {e}"))?;
        if f.is_dir() || f.size() > MAX_FILE_BYTES {
            continue;
        }
        let Some(name) = f.enclosed_name().map(|p| p.to_string_lossy().into_owned()) else { continue };
        let mut buf = Vec::with_capacity(f.size() as usize);
        f.by_ref().take(MAX_FILE_BYTES).read_to_end(&mut buf).map_err(|e| format!("could not read {name}: {e}"))?;
        files.insert(zip_key(&name), buf);
    }
    let jsons: Vec<String> = files.keys().filter(|k| k.ends_with(".json")).cloned().collect();
    if jsons.is_empty() {
        return Err("the zip has no pack .json file".into());
    }
    for json_key in jsons {
        let text = String::from_utf8_lossy(&files[&json_key]).into_owned();
        let base = json_key.rsplit_once('/').map(|(d, _)| format!("{d}/")).unwrap_or_default();
        let defs = match parse_pack_json(&text) {
            Ok(d) => d,
            Err(e) => {
                result.skipped.push(format!("{json_key}: {e}"));
                continue;
            }
        };
        for def in defs {
            let mut read = |f: &str| files.get(&zip_key(&format!("{base}{f}"))).cloned();
            match store_pack(&def, &mut read) {
                Ok(e) => result.imported.push(e),
                Err(e) => result.skipped.push(format!("{}: {e}", def.name)),
            }
        }
    }
    Ok(())
}

/// Import a .zip with one or more packs.
#[tauri::command]
pub fn import_custom_packs(path: String) -> Result<ImportResult, String> {
    let p = Path::new(&path);
    let mut result = ImportResult { imported: Vec::new(), skipped: Vec::new() };
    match p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("zip") => import_zip_file(p, &mut result)?,
        _ => return Err("Choose a pack .zip file".into()),
    }
    if result.imported.is_empty() {
        let why = result.skipped.join("; ");
        return Err(if why.is_empty() { "No valid packs found".into() } else { format!("No valid packs found ({why})") });
    }
    crate::applog::event(&format!(
        "custom_images: imported {} pack(s), skipped {}",
        result.imported.len(),
        result.skipped.len()
    ));
    Ok(result)
}

fn read_entry(id: &str) -> Option<LibraryEntry> {
    if !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let text = std::fs::read_to_string(library_dir().join(id).join("meta.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png))
}

#[derive(Serialize)]
pub struct LibraryItem {
    #[serde(flatten)]
    entry: LibraryEntry,
    thumb: Option<String>,
    active: bool,
    /// Boost packs: "both", "blue" or "orange" while active.
    team: Option<&'static str>,
}

#[tauri::command]
pub fn list_custom_library() -> Vec<LibraryItem> {
    let active: Vec<String> = [Kind::Ball, Kind::Decal, Kind::Score]
        .iter()
        .filter_map(|k| std::fs::read_to_string(active_dir(*k).join("id.txt")).ok())
        .collect();
    let (blue, orange) = boost_teams();
    let mut out: Vec<LibraryItem> = std::fs::read_dir(library_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| read_entry(&d.file_name().to_string_lossy()))
        .map(|entry| {
            let thumb = std::fs::read(library_dir().join(&entry.id).join("thumb.png")).ok().map(|p| data_url(&p));
            let team = if entry.kind != Kind::Boost {
                None
            } else if blue.as_deref() == Some(entry.id.as_str()) {
                Some(if orange.is_some() { "blue" } else { "both" })
            } else if orange.as_deref() == Some(entry.id.as_str()) {
                Some("orange")
            } else {
                None
            };
            let is_active = active.contains(&entry.id) || team.is_some();
            LibraryItem { entry, thumb, active: is_active, team }
        })
        .collect();
    out.sort_by(|a, b| b.entry.imported_at.cmp(&a.entry.imported_at));
    out
}

/// Build a boost meter or top bar pack from single images picked in the app
/// (slot code -> file path) and make it the active one.
#[tauri::command]
pub fn import_hud_images(kind: String, name: String, files: BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    let kind = Kind::parse(&kind)?;
    let slots: &[(&str, &str)] = match kind {
        Kind::Boost => &BOOST_SLOTS,
        Kind::Score => &SCORE_SLOTS,
        _ => return Err("Only the boost meter and the top bar take single images".into()),
    };
    let files: Vec<(String, String)> = slots
        .iter()
        .filter_map(|(code, _)| files.get(*code).filter(|p| !p.trim().is_empty()).map(|p| (code.to_string(), p.clone())))
        .collect();
    if files.is_empty() {
        return Err("Pick at least one image".into());
    }
    for (_, path) in &files {
        let size = std::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?.len();
        if size > MAX_FILE_BYTES {
            return Err(format!("{path} is too large"));
        }
    }
    let name = name.trim();
    let def = PackDef {
        name: if name.is_empty() { kind.name().to_string() } else { name.to_string() },
        kind,
        body: None,
        files,
    };
    let entry = store_pack(&def, &mut |path| std::fs::read(path).ok())?;
    apply_custom_pack(entry.id)
}

/// Boost pack ids in use: (blue or both teams, orange only).
fn boost_teams() -> (Option<String>, Option<String>) {
    let read = |f: &str| std::fs::read_to_string(active_dir(Kind::Boost).join(f)).ok().filter(|s| !s.is_empty());
    (read("id.txt"), read("orange.txt"))
}

/// Rebuild the active boost meter from a blue (or both teams) pack and an
/// optional orange pack, whose images are served with an "O" prefix.
fn set_boost_teams(blue: Option<String>, orange: Option<String>) -> Result<BTreeMap<String, String>, String> {
    let (blue, orange) = match (blue, orange) {
        (None, Some(o)) => (Some(o), None),
        (b, o) if b == o => (b, None),
        other => other,
    };
    let dst = active_dir(Kind::Boost);
    let _ = std::fs::remove_dir_all(&dst);
    let mut changes = BTreeMap::new();
    let Some(blue) = blue else {
        changes.insert(Kind::Boost.hash_key().to_string(), String::new());
        changes.insert(Kind::Boost.slots_key().to_string(), String::new());
        return crate::rlim_cfg::save(&changes);
    };
    std::fs::create_dir_all(&dst).map_err(|e| format!("Could not create {}: {e}", dst.display()))?;
    let mut slots = Vec::new();
    for (id, prefix) in [(Some(blue.as_str()), ""), (orange.as_deref(), "O")] {
        let Some(id) = id else { continue };
        let entry = read_entry(id).ok_or("That pack is no longer in the library")?;
        if entry.kind != Kind::Boost {
            return Err("That is not a boost meter pack".into());
        }
        for code in &entry.slots {
            std::fs::copy(library_dir().join(id).join(format!("{code}.png")), dst.join(format!("{prefix}{code}.png")))
                .map_err(|e| format!("Could not copy an image: {e}"))?;
            slots.push(format!("{prefix}{code}"));
        }
    }
    std::fs::write(dst.join("id.txt"), &blue).ok();
    if let Some(o) = &orange {
        std::fs::write(dst.join("orange.txt"), o).ok();
    }
    let hash: String = Sha256::digest(format!("{blue}/{}", orange.clone().unwrap_or_default()).as_bytes())
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect();
    changes.insert(Kind::Boost.hash_key().to_string(), hash);
    changes.insert(Kind::Boost.slots_key().to_string(), format!(",{},", slots.join(",")));
    crate::applog::event(&format!("custom_images: boost meter blue={blue} orange={}", orange.as_deref().unwrap_or("-")));
    crate::rlim_cfg::save(&changes)
}

/// Use a boost pack for "both" teams, or only for "blue" or "orange".
#[tauri::command]
pub fn apply_boost_team(id: String, team: String) -> Result<BTreeMap<String, String>, String> {
    let (blue, orange) = boost_teams();
    match team.as_str() {
        "both" => set_boost_teams(Some(id), None),
        "blue" => set_boost_teams(Some(id), orange),
        "orange" => set_boost_teams(blue, Some(id)),
        _ => Err("Unknown team".into()),
    }
}

/// Make a library pack the active decal or ball.
#[tauri::command]
pub fn apply_custom_pack(id: String) -> Result<BTreeMap<String, String>, String> {
    let entry = read_entry(&id).ok_or("That pack is no longer in the library")?;
    if entry.kind == Kind::Boost {
        return set_boost_teams(Some(id), None);
    }
    let src = library_dir().join(&id);
    let dst = active_dir(entry.kind);
    let _ = std::fs::remove_dir_all(&dst);
    std::fs::create_dir_all(&dst).map_err(|e| format!("Could not create {}: {e}", dst.display()))?;
    for code in &entry.slots {
        std::fs::copy(src.join(format!("{code}.png")), dst.join(format!("{code}.png")))
            .map_err(|e| format!("Could not copy an image: {e}"))?;
    }
    std::fs::write(dst.join("id.txt"), &entry.id).ok();
    let mut changes = BTreeMap::new();
    changes.insert(entry.kind.hash_key().to_string(), entry.id.chars().take(12).collect());
    changes.insert(entry.kind.slots_key().to_string(), entry.slots.join(","));
    if entry.kind == Kind::Decal {
        changes.insert("RLIM.DecalBody.v1".to_string(), entry.body.map(|b| b.to_string()).unwrap_or_default());
    }
    crate::applog::event(&format!("custom_images: applied {} \"{}\"", entry.kind.name(), entry.name));
    crate::rlim_cfg::save(&changes)
}

/// Turn off the active decal or ball (the library keeps the pack).
#[tauri::command]
pub fn clear_custom_image(kind: String) -> Result<BTreeMap<String, String>, String> {
    let kind = Kind::parse(&kind)?;
    let _ = std::fs::remove_dir_all(active_dir(kind));
    let mut changes = BTreeMap::new();
    changes.insert(kind.hash_key().to_string(), String::new());
    changes.insert(kind.slots_key().to_string(), String::new());
    if kind == Kind::Decal {
        changes.insert("RLIM.DecalBody.v1".to_string(), String::new());
    }
    crate::rlim_cfg::save(&changes)
}

/// Remove a pack from the library; if it was active, turn it off too.
#[tauri::command]
pub fn delete_custom_pack(id: String) -> Result<BTreeMap<String, String>, String> {
    let entry = read_entry(&id).ok_or("That pack is no longer in the library")?;
    if entry.kind == Kind::Boost {
        let (blue, orange) = boost_teams();
        let keep = |t: Option<String>| t.filter(|t| *t != id);
        let in_use = blue.as_deref() == Some(id.as_str()) || orange.as_deref() == Some(id.as_str());
        let result = if in_use { set_boost_teams(keep(blue), keep(orange)) } else { Ok(crate::rlim_cfg::load()) };
        let _ = std::fs::remove_dir_all(library_dir().join(&id));
        return result;
    }
    let active = std::fs::read_to_string(active_dir(entry.kind).join("id.txt")).ok();
    let _ = std::fs::remove_dir_all(library_dir().join(&id));
    if active.as_deref() == Some(id.as_str()) {
        return clear_custom_image(entry.kind.name().to_string());
    }
    Ok(crate::rlim_cfg::load())
}

/// The PNG for `/rlim/<kind>/<hash>/<slot>.png` (the active pack).
pub fn served_png(path: &str) -> Option<Vec<u8>> {
    let rest = path.strip_prefix("/rlim/")?;
    let mut parts = rest.split('/');
    // The proxy lowercases request paths, so match kind and slot in any case.
    let kind = Kind::parse(&parts.next()?.to_ascii_lowercase()).ok()?;
    let _hash = parts.next()?;
    let slot = parts.next()?.split(['.', '?']).next()?.to_ascii_uppercase();
    let slot = slot.as_str();
    let known = match kind {
        Kind::Decal => DECAL_SLOTS.iter().any(|(c, _, _)| *c == slot),
        Kind::Ball => BALL_SLOTS.iter().any(|(c, _)| *c == slot),
        Kind::Boost => BOOST_SLOTS.iter().any(|(c, _)| *c == slot.strip_prefix('O').filter(|s| s.len() == 2).unwrap_or(slot)),
        Kind::Score => SCORE_SLOTS.iter().any(|(c, _)| *c == slot),
    };
    if !known {
        return None;
    }
    std::fs::read(active_dir(kind).join(format!("{slot}.png"))).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flat_boost_pack() {
        let text = "{
	\"2025 rlcs blue\": {
        \"Background\": \"rlcs.png\",
        \"Fill\": \"rlcsblue.png\",
        \"Tint\": \"tint.png\",
		\"Glow\": \"tint.png\"
    }
}";
        let packs = parse_pack_json(text).unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].kind, Kind::Boost);
        assert_eq!(packs[0].name, "2025 rlcs blue");
        let codes: Vec<_> = packs[0].files.iter().map(|(c, f)| format!("{c}={f}")).collect();
        assert_eq!(codes, ["BG=rlcs.png", "FL=rlcsblue.png", "TP=tint.png", "GL=tint.png"]);
    }

    #[test]
    fn parses_decal_pack_with_leading_tab() {
        let defs = parse_pack_json("\t{\n \"Fennec - Printstream\": { \"BodyID\": 4284, \"SkinID\": 0,\n \"Chassis\": {\"Masks\": \"\", \"Diffuse\": \"\"},\n \"Body\": {\"Diffuse\": \"d.png\", \"Skin\": \"s.png\"} } }").unwrap();
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].name, "Fennec - Printstream");
        assert_eq!(defs[0].kind, Kind::Decal);
        assert_eq!(defs[0].body, Some(4284));
        let codes: Vec<&str> = defs[0].files.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(codes, ["BD", "BS"]);
    }

    #[test]
    fn parses_ball_pack() {
        let defs = parse_pack_json(r#"{ "DIG 2026 Ball": { "Group": "", "Params": { "Diffuse": "b.png", "Normal": "n.png" } } }"#).unwrap();
        assert_eq!(defs[0].kind, Kind::Ball);
        let codes: Vec<&str> = defs[0].files.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(codes, ["D", "N"]);
    }

    #[test]
    fn rejects_non_pack_json() {
        assert!(parse_pack_json(r#"{ "name": "x" }"#).is_err());
        assert!(parse_pack_json("[1,2]").is_err());
        assert!(parse_pack_json("not json").is_err());
    }

    #[test]
    fn zip_keys_ignore_case_and_separators() {
        assert_eq!(zip_key("Pack\\Printstream_FEN_Diffuse.png"), "pack/printstream_fen_diffuse.png");
    }

    #[test]
    fn slot_lookup_ignores_case() {
        // Lowercased by the proxy: still a known slot (file may not exist here).
        let p = "/rlim/decal/abc/bd.png";
        let rest = p.strip_prefix("/rlim/").unwrap();
        let slot = rest.split('/').nth(2).unwrap().split(['.', '?']).next().unwrap().to_ascii_uppercase();
        assert!(DECAL_SLOTS.iter().any(|(c, _, _)| *c == slot));
    }

    #[test]
    fn serves_only_known_slots() {
        assert!(served_png("/rlim/decal/abc/XX.png").is_none());
        assert!(served_png("/rlim/other/abc/D.png").is_none());
    }

    #[test]
    fn library_ids_are_hex_only() {
        assert!(read_entry("../../etc").is_none());
    }
}
