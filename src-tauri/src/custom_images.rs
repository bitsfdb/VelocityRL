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
//! Importing checks the format and copies valid packs into the library
//! (`custom_images/library/<id>/`). Applying a pack copies its images to the
//! active slot (`custom_images/<kind>/`), which the local proxy serves to the
//! game hooks (`/rlim/<kind>/<hash>/<slot>.png`). Settings sent to the game:
//!   RLIM.DecalImg.v1 / RLIM.BallImg.v1      hash of the active pack (empty = off)
//!   RLIM.DecalSlots.v1 / RLIM.BallSlots.v1  slots present, e.g. "BD,BS" / "D,N"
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
    Banner,
}

impl Kind {
    fn parse(kind: &str) -> Result<Self, String> {
        match kind {
            "ball" => Ok(Kind::Ball),
            "decal" => Ok(Kind::Decal),
            "banner" => Ok(Kind::Banner),
            other => Err(format!("Unknown kind {other:?}")),
        }
    }
    fn name(self) -> &'static str {
        match self {
        Kind::Ball => "ball",
        Kind::Decal => "decal",
        Kind::Banner => "banner",
    }
}
fn hash_key(self) -> &'static str {
    match self {
        Kind::Ball => "RLIM.BallImg.v1",
        Kind::Decal => "RLIM.DecalImg.v1",
        Kind::Banner => "RLIM.BannerImg.v1",
    }
}
fn slots_key(self) -> &'static str {
    match self {
        Kind::Ball => "RLIM.BallSlots.v1",
        Kind::Decal => "RLIM.DecalSlots.v1",
        Kind::Banner => "RLIM.BannerSlots.v1",
    }
}
fn main_slot(self) -> &'static str {
    match self {
        Kind::Ball => "D",
        Kind::Decal => "BD",
        Kind::Banner => "B",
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
// (slot code, Scaleform texture name) for the AI player banner layers.
const BANNER_SLOTS: [(&str, &str); 3] = [
    ("B", "PlayerBanner_AI_420x100"),
    ("H", "PlayerBanner_AIHighlights_420x100"),
    ("I", "Banner_128x128"),
];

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
        return Err("no decal or ball packs in it".into());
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
}

#[tauri::command]
pub fn list_custom_library() -> Vec<LibraryItem> {
    let active: Vec<String> = [Kind::Ball, Kind::Decal, Kind::Banner]
        .iter()
        .filter_map(|k| std::fs::read_to_string(active_dir(*k).join("id.txt")).ok())
        .collect();
    let mut out: Vec<LibraryItem> = std::fs::read_dir(library_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| read_entry(&d.file_name().to_string_lossy()))
        .map(|entry| {
            let thumb = std::fs::read(library_dir().join(&entry.id).join("thumb.png")).ok().map(|p| data_url(&p));
            let is_active = active.contains(&entry.id);
            LibraryItem { entry, thumb, active: is_active }
        })
        .collect();
    out.sort_by(|a, b| b.entry.imported_at.cmp(&a.entry.imported_at));
    out
}

/// Make a library pack the active decal or ball.
#[tauri::command]
pub fn apply_custom_pack(id: String) -> Result<BTreeMap<String, String>, String> {
    let entry = read_entry(&id).ok_or("That pack is no longer in the library")?;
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
        let current = crate::rlim_cfg::load();
        let current_id = current.get("RLIM.CDecal.ID.v1").cloned().unwrap_or_default();
        let current_body = current.get("RLIM.CDecal.Body.v1").cloned().unwrap_or_default();
        let pack_body = entry.body.map(|b| b.to_string()).unwrap_or_default();
        // A donor decal only works on its own car ("0" means universal). Drop a
        // stale donor (or one chosen before the body was recorded) so the custom
        // art is not silently left off by an incompatible swap.
        let fits = current_body == "0" || current_body == pack_body;
        if !current_id.is_empty() && !fits {
            changes.insert("RLIM.CDecal.ID.v1".to_string(), String::new());
            changes.insert("RLIM.CDecal.Body.v1".to_string(), String::new());
        }
        changes.insert("RLIM.DecalBody.v1".to_string(), pack_body);
        changes.insert("RLIM.CDecal.Name.v1".to_string(), entry.name.clone());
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
        changes.insert("RLIM.CDecal.Name.v1".to_string(), String::new());
        changes.insert("RLIM.CDecal.Body.v1".to_string(), String::new());
    }
    crate::rlim_cfg::save(&changes)
}

/// The garage icon for the AI banner, as a data URL for the app UI.
#[tauri::command]
pub fn get_bot_banner_icon() -> String {
    data_url(include_bytes!("../../resources/bot_banner/icon.png"))
}

/// AI banner art served at /rlim/bnr?ti=<team index>&slot=<B|H|I>.
/// ti=0 is blue, ti=1 is orange; the icon is shared.
/// The user's own banner picture, drawn instead of the built-in bot art.
fn own_banner_file(name: &str) -> PathBuf {
    root().join("own_banner").join(name)
}

/// Fit the chosen picture to the two shapes the game asks for.
#[tauri::command]
pub fn set_own_banner(path: String) -> Result<(), String> {
    let size = std::fs::metadata(&path).map_err(|e| format!("Could not read the picture: {e}"))?.len();
    if size > 16 * 1024 * 1024 {
        return Err("The picture must be smaller than 16 MB".into());
    }
    let img = image::open(&path).map_err(|e| format!("That is not a PNG, JPG or WebP picture: {e}"))?;
    std::fs::create_dir_all(root().join("own_banner")).map_err(|e| format!("Could not create the banner folder: {e}"))?;
    for (name, w, h) in [("B.png", 420, 100), ("I.png", 128, 128)] {
        img.resize_to_fill(w, h, image::imageops::FilterType::Lanczos3)
            .save_with_format(own_banner_file(name), image::ImageFormat::Png)
            .map_err(|e| format!("Could not save the banner: {e}"))?;
    }
    let bytes = std::fs::read(own_banner_file("B.png")).map_err(|e| format!("Could not read the banner: {e}"))?;
    let digest = <sha2::Sha256 as sha2::Digest>::digest(&bytes);
    set_banner_rev(digest.iter().take(6).map(|b| format!("{b:02x}")).collect())
}

fn set_banner_rev(rev: String) -> Result<(), String> {
    crate::rlim_cfg::save(&BTreeMap::from([("RLIM.BannerRev.v1".to_string(), rev)])).map(|_| ())
}

#[tauri::command]
pub fn clear_own_banner() -> Result<(), String> {
    let _ = std::fs::remove_dir_all(root().join("own_banner"));
    set_banner_rev(String::new())
}

#[tauri::command]
pub fn has_own_banner() -> bool {
    own_banner_file("B.png").is_file()
}

/// Served for the glow layer while a custom picture is used, so the bot
/// highlights are not drawn over it.
fn blank_png(w: u32, h: u32) -> Option<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(w, h).write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// The same picture with its colour removed; transparency is kept.
fn greyscale(png: &[u8]) -> Option<Vec<u8>> {
    let grey = image::load_from_memory(png).ok()?.grayscale().into_rgba8();
    let mut out = std::io::Cursor::new(Vec::new());
    grey.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// How the game turns the banner's two layers into colour, per team. Each is
/// (red, green, blue) for the grey art, then for the highlights layer, then the
/// backing colour showing through, all out of 255. Fitted against the game's
/// own bot banners (blue team, orange team); "none" is the average of the two.
struct Look {
    art: [f32; 3],
    glow: [f32; 3],
    back: [f32; 3],
}
const LOOK_BLUE: Look = Look { art: [22.9, 53.5, 185.4], glow: [43.4, 113.1, 177.6], back: [1.1, 12.4, 36.5] };
const LOOK_ORANGE: Look = Look { art: [178.3, 66.8, 23.6], glow: [166.3, 135.6, 42.7], back: [32.8, 15.3, 0.8] };
const LOOK_NONE: Look = Look { art: [88.0, 88.0, 88.0], glow: [113.0, 113.0, 113.0], back: [16.0, 16.0, 16.0] };

/// Your banner as the game draws a bot's: the original grey art and the
/// highlights layer, both in the team colour. Measured against the game's own
/// bot banners, the two layers are weighted and added together. Your banner is
/// one flat picture, so they have to be combined here.
fn game_look(look: &Look) -> Option<Vec<u8>> {
    // The blue art has the original grey in its blue channel (that colour is 1.0).
    let base = image::load_from_memory(include_bytes!("../../resources/bot_banner/blue/PlayerBanner_AI_420x100.png"))
        .ok()?
        .into_rgba8();
    let glow = image::load_from_memory(include_bytes!("../../resources/bot_banner/blue/PlayerBanner_AIHighlights_420x100.png"))
        .ok()?
        .into_rgba8();
    if base.dimensions() != glow.dimensions() {
        return None;
    }
    let mut out = image::RgbaImage::new(base.width(), base.height());
    for (x, y, px) in out.enumerate_pixels_mut() {
        let b = base.get_pixel(x, y);
        let g = glow.get_pixel(x, y);
        let grey = f32::from(b[2]) / 255.0;
        let lit = f32::from(g[3]) / 255.0;
        for c in 0..3 {
            px[c] = (look.art[c] * grey + look.glow[c] * lit + look.back[c]).round().clamp(0.0, 255.0) as u8;
        }
        px[3] = b[3].max((lit * 255.0 * 0.8).round() as u8);
    }
    let mut png = std::io::Cursor::new(Vec::new());
    out.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

pub fn served_banner(path: &str) -> Option<Vec<u8>> {
    let query = path.split('?').nth(1)?;
    let (mut ti, mut slot, mut mine) = (None, None, false);
    for part in query.split('&') {
        let mut kv = part.splitn(2, '=');
        let k = kv.next()?.to_ascii_lowercase();
        let v = kv.next()?;
        if k == "ti" { ti = Some(v); }
        if k == "slot" { slot = Some(v.to_ascii_uppercase()); }
        if k == "me" { mine = v == "1"; }
    }
    let slot = slot?;
    // A request without a team is always your own banner (menus); in a match
    // `me=1` marks it. Anything else is a bot and never gets your picture.
    let mine = mine || ti.is_none();
    let picture = crate::rlim_cfg::load()
        .get("RLIM.PlayerBanner.v1")
        .map_or(true, |mode| mode != "2");
    if mine && picture && own_banner_file("B.png").is_file() {
        return match slot.as_str() {
            "B" => std::fs::read(own_banner_file("B.png")).ok(),
            "H" => blank_png(420, 100),
            "I" => std::fs::read(own_banner_file("I.png")).ok(),
            _ => None,
        };
    }
    // No team in the request (menus): the art without a team colour.
    let Some(ti) = ti else {
        return match slot.as_str() {
            "B" => game_look(&LOOK_NONE),
            "H" => greyscale(include_bytes!("../../resources/bot_banner/blue/PlayerBanner_AIHighlights_420x100.png")),
            "I" => Some(include_bytes!("../../resources/bot_banner/icon.png").to_vec()),
            _ => None,
        };
    };
    if mine && slot == "B" {
        return match ti {
            "0" => game_look(&LOOK_BLUE),
            "1" => game_look(&LOOK_ORANGE),
            _ => None,
        };
    }
    let img: &[u8] = match (ti, slot.as_str()) {
        ("0", "B") => include_bytes!("../../resources/bot_banner/blue/PlayerBanner_AI_420x100.png"),
        ("0", "H") => include_bytes!("../../resources/bot_banner/blue/PlayerBanner_AIHighlights_420x100.png"),
        ("1", "B") => include_bytes!("../../resources/bot_banner/orange/PlayerBanner_AI_420x100.png"),
        ("1", "H") => include_bytes!("../../resources/bot_banner/orange/PlayerBanner_AIHighlights_420x100.png"),
        (_, "I") => include_bytes!("../../resources/bot_banner/icon.png"),
        _ => return None,
    };
    Some(img.to_vec())
}

/// Remove a pack from the library; if it was active, turn it off too.
#[tauri::command]
pub fn delete_custom_pack(id: String) -> Result<BTreeMap<String, String>, String> {
    let entry = read_entry(&id).ok_or("That pack is no longer in the library")?;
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
        Kind::Banner => BANNER_SLOTS.iter().any(|(c, _)| *c == slot),
    };
    if !known {
        return None;
    }
    std::fs::read(active_dir(kind).join(format!("{slot}.png"))).ok()
}

#[cfg(test)]
#[path = "../local_tests/custom_images/tests.rs"]
mod tests;
