/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Custom boost meter: the HUD movie draws the meter from four DXT5 textures
//! stored in GFX_Hud_SF.upk. The game file is only read: the active boost
//! pack's images go into an override copy in `CookedPCConsole\mods`, which the
//! game loads in its place. It follows the vanilla switch: the copy is there
//! while the proxy runs and removed when it stops.

use crate::upk::{mapscan, package::Package};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FILE: &str = "GFX_Hud_SF.upk";
const MODS: &str = "mods";

/// (pack slot code, texture export name)
const TEXTURES: [(&str, &str); 4] = [
    ("BG", "BoostMeter_Background"),
    ("FL", "BoostMeter_Fill"),
    ("TP", "BoostMeter_FillTintablePortion"),
    ("GL", "BoostMeter_Glow"),
];

static LOCK: Mutex<()> = Mutex::new(());
static COOKED: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_game_dir(game_dir: &Path) {
    if let Ok(mut d) = COOKED.lock() {
        *d = crate::upk::palette::resolve_cooked_dir(game_dir).ok();
    }
}

fn i32_at(d: &[u8], o: usize) -> Option<i32> {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()))
}

/// Offset and size of a DXT5 texture's first mip inside its export data.
/// After the properties: source art bulk header (12 bytes, empty), mip
/// count, then the first mip's bulk header (flags, element count, size on
/// disk) and its pixels, stored in the package.
fn mip_span(pkg: &Package, idx: usize) -> Result<(usize, usize, u32, u32), String> {
    let e = &pkg.exports[idx];
    let p = mapscan::props(pkg, e);
    let w = p.map.get("SizeX").and_then(|p| p.int).ok_or("texture width missing")?;
    let h = p.map.get("SizeY").and_then(|p| p.int).ok_or("texture height missing")?;
    if p.map.get("Format").and_then(|p| p.name.clone()).as_deref() != Some("PF_DXT5") {
        return Err("texture is not DXT5".into());
    }
    let n = (w * h) as usize;
    let o = p.end.ok_or("texture properties not read")? + 12;
    let mips = i32_at(&e.data, o).ok_or("texture data too short")?;
    let count = i32_at(&e.data, o + 8);
    let disk = i32_at(&e.data, o + 12);
    let at = o + 16;
    if mips < 1 || count != Some(n as i32) || disk != Some(n as i32) || at + n > e.data.len() {
        return Err("texture layout not recognized (the game may have updated)".into());
    }
    Ok((at, n, w as u32, h as u32))
}

/// The DXT5 pixels for one slot, from a PNG resized to the texture's size.
fn encode(path: &Path, w: u32, h: u32) -> Result<Vec<u8>, String> {
    let img = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let img = if img.width() != w || img.height() != h {
        img.resize_exact(w, h, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let dds = crate::upk::decal_compiler::encode_to_dxt5_dds(&img.to_rgba8());
    dds.get(128..128 + (w * h) as usize).map(<[u8]>::to_vec).ok_or_else(|| "encoder output too short".to_string())
}

/// A copy of the stock HUD package with the pack's images in place of the
/// boost meter textures. Slots the pack lacks keep the game's art.
pub fn build(stock: &[u8], images: &std::collections::BTreeMap<String, PathBuf>) -> Result<Vec<u8>, String> {
    let keys = crate::upk::crypto::load_keys(include_str!("../resources/keys.txt"));
    let mut pkg = Package::open(stock, &keys).map_err(|e| format!("read {FILE}: {e}"))?;
    let mut replaced = 0;
    for (code, name) in TEXTURES {
        let Some(path) = images.get(code) else { continue };
        let idx = pkg
            .exports
            .iter()
            .position(|e| pkg.name(e.name) == name && pkg.class_name(e.class) == "Texture2D")
            .ok_or_else(|| format!("{name} not found: the game may have updated"))?;
        let (at, n, w, h) = mip_span(&pkg, idx).map_err(|e| format!("{name}: {e}"))?;
        let pixels = encode(path, w, h)?;
        pkg.exports[idx].data[at..at + n].copy_from_slice(&pixels);
        replaced += 1;
    }
    if replaced == 0 {
        return Err("the boost pack has no images".into());
    }
    pkg.write().map_err(|e| format!("write {FILE}: {e}"))
}

fn locked(e: &std::io::Error) -> String {
    if e.raw_os_error() == Some(32) {
        "Rocket League is open. The boost meter applies the next time you start it with VelocityRL.".into()
    } else {
        format!("{FILE}: {e}")
    }
}

fn install(cooked: &Path, images: &std::collections::BTreeMap<String, PathBuf>) -> Result<(), String> {
    let stock = cooked.join(FILE);
    let bytes = std::fs::read(&stock).map_err(|e| format!("{}: {e}", stock.display()))?;
    let patched = build(&bytes, images)?;
    let dir = cooked.join(MODS);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, &patched).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, dir.join(FILE)).map_err(|e| locked(&e))?;
    crate::applog::event("boost meter: override installed in mods");
    Ok(())
}

fn remove(cooked: &Path) -> Result<(), String> {
    let path = cooked.join(MODS).join(FILE);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| locked(&e))?;
        crate::applog::event("boost meter: override removed");
    }
    Ok(())
}

/// Match the game file to the active pack (`active`: VelocityRL is running).
pub fn sync(active: bool) -> Result<(), String> {
    let Some(cooked) = COOKED.lock().ok().and_then(|d| d.clone()) else { return Ok(()) };
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let images = crate::custom_images::active_boost_images();
    let result = if active && !images.is_empty() { install(&cooked, &images) } else { remove(&cooked) };
    if let Err(e) = &result {
        crate::applog::event(&format!("boost meter: {e}"));
    }
    result
}

/// Follow the vanilla switch (see `vanilla::write`).
pub fn follow(active: bool) {
    if active {
        std::thread::spawn(move || {
            let _ = sync(true);
        });
    } else {
        let _ = sync(false);
    }
}
