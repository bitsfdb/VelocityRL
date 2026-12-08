/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Custom boost meter: the HUD movie draws the meter from four DXT5 textures
//! stored in GFX_Hud_SF.upk. The game file is only read (and renamed aside
//! while the override is active): the active boost pack's images go into an
//! override copy in `CookedPCConsole\mods`, which the game loads in its place. It follows the vanilla switch: the copy is there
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
    let blocks = crate::upk::decal_compiler::compress_bc3(&img.to_rgba8());
    if blocks.len() != (w * h) as usize {
        return Err("encoder output has the wrong size".into());
    }
    Ok(blocks)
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

/// The game's own file while the override is active, renamed so only one
/// package named GFX_Hud_SF exists (two give an "Ambiguous package name"
/// error at startup). Its bytes are never changed.
const PARKED: &str = "GFX_Hud_SF.upk.vrl_bak";

fn install(cooked: &Path, images: &std::collections::BTreeMap<String, PathBuf>) -> Result<(), String> {
    let original = cooked.join(FILE);
    let parked = cooked.join(PARKED);
    let stock = if parked.exists() { parked.clone() } else { original.clone() };
    let bytes = std::fs::read(&stock).map_err(|e| format!("{}: {e}", stock.display()))?;
    let patched = build(&bytes, images)?;
    let dir = cooked.join(MODS);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, &patched).map_err(|e| format!("{}: {e}", tmp.display()))?;
    if original.exists() {
        if parked.exists() {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("both {FILE} and {PARKED} exist; verify the game files"));
        }
        std::fs::rename(&original, &parked).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            locked(&e)
        })?;
    }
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
    let parked = cooked.join(PARKED);
    let original = cooked.join(FILE);
    if parked.exists() && !original.exists() {
        std::fs::rename(&parked, &original).map_err(|e| locked(&e))?;
    }
    Ok(())
}

/// Match the game file to the active pack (`active`: VelocityRL is running).
pub fn sync(active: bool) -> Result<(), String> {
    let Some(cooked) = COOKED.lock().ok().and_then(|d| d.clone()) else { return Ok(()) };
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let images = crate::custom_images::active_boost_images();
    let result = if active && !images.is_empty() {
        // A failed rebuild (e.g. the game updated its HUD) must not leave an
        // override from an older game version behind.
        install(&cooked, &images).inspect_err(|_| {
            let _ = remove(&cooked);
        })
    } else {
        remove(&cooked)
    };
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

/// Decode DXT5 (BC3) blocks into RGBA.
fn decode_dxt5(data: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let mut out = vec![0u8; w * h * 4];
    let bw = w.div_ceil(4);
    for (b, blk) in data.chunks_exact(16).enumerate() {
        let (bx, by) = ((b % bw) * 4, (b / bw) * 4);
        if by >= h {
            break;
        }
        let (a0, a1) = (blk[0] as u32, blk[1] as u32);
        let mut alphas = [a0, a1, 0, 0, 0, 0, 0, 255];
        if a0 > a1 {
            for i in 1..7 {
                alphas[i + 1] = ((7 - i as u32) * a0 + i as u32 * a1) / 7;
            }
        } else {
            for i in 1..5 {
                alphas[i + 1] = ((5 - i as u32) * a0 + i as u32 * a1) / 5;
            }
            alphas[6] = 0;
        }
        let abits = u64::from_le_bytes([blk[2], blk[3], blk[4], blk[5], blk[6], blk[7], 0, 0]);
        let c = |v: u16| [((v >> 11) & 31) as u32 * 255 / 31, ((v >> 5) & 63) as u32 * 255 / 63, (v & 31) as u32 * 255 / 31];
        let (c0, c1) = (c(u16::from_le_bytes([blk[8], blk[9]])), c(u16::from_le_bytes([blk[10], blk[11]])));
        let colors = [
            c0,
            c1,
            [0, 1, 2].map(|k| (2 * c0[k] + c1[k]) / 3),
            [0, 1, 2].map(|k| (c0[k] + 2 * c1[k]) / 3),
        ];
        let cbits = u32::from_le_bytes([blk[12], blk[13], blk[14], blk[15]]);
        for p in 0..16 {
            let (x, y) = (bx + p % 4, by + p / 4);
            if x >= w || y >= h {
                continue;
            }
            let col = colors[((cbits >> (2 * p)) & 3) as usize];
            let i = (y * w + x) * 4;
            out[i..i + 3].copy_from_slice(&[col[0] as u8, col[1] as u8, col[2] as u8]);
            out[i + 3] = alphas[((abits >> (3 * p)) & 7) as usize] as u8;
        }
    }
    out
}

#[derive(Clone)]
struct Layer {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

/// The stock boost meter textures (background, fill, team part, glow).
fn stock_layers() -> Result<[Layer; 4], String> {
    static CACHE: Mutex<Option<(String, [Layer; 4])>> = Mutex::new(None);
    let cooked = COOKED.lock().ok().and_then(|d| d.clone()).ok_or("Set your Rocket League folder in Settings first.")?;
    // While the override is active the stock file is parked aside and only the
    // override copy lives in `mods`; read the parked stock, never the override.
    let parked = cooked.join(PARKED);
    let path = if parked.exists() { parked } else { cooked.join(FILE) };
    let meta = std::fs::metadata(&path).map_err(|e| format!("{FILE}: {e}"))?;
    let key = format!("{}-{:?}", meta.len(), meta.modified().ok());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, l)) = cache.as_ref() {
        if *k == key {
            return Ok(l.clone());
        }
    }
    let keys = crate::upk::crypto::load_keys(include_str!("../resources/keys.txt"));
    let pkg = Package::open(&std::fs::read(&path).map_err(|e| e.to_string())?, &keys).map_err(|e| format!("read {FILE}: {e}"))?;
    let mut layers = Vec::new();
    for (_, name) in TEXTURES {
        let idx = pkg
            .exports
            .iter()
            .position(|e| pkg.name(e.name) == name && pkg.class_name(e.class) == "Texture2D")
            .ok_or_else(|| format!("{name} not found: the game may have updated"))?;
        let (at, n, w, h) = mip_span(&pkg, idx).map_err(|e| format!("{name}: {e}"))?;
        layers.push(Layer { w, h, rgba: decode_dxt5(&pkg.exports[idx].data[at..at + n], w, h) });
    }
    let layers: [Layer; 4] = layers.try_into().map_err(|_| "missing textures")?;
    *cache = Some((key, layers.clone()));
    Ok(layers)
}

/// Colors for "make your own" (hex "#rrggbb"; empty = keep the game's).
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct BoostStyle {
    #[serde(default)]
    pub fill_a: String,
    #[serde(default)]
    pub fill_b: String,
    #[serde(default)]
    pub tint: String,
    #[serde(default)]
    pub lines: String,
    #[serde(default)]
    pub bg: String,
    #[serde(default = "full")]
    pub bg_alpha: u8,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default = "full")]
    pub image_alpha: u8,
}

fn full() -> u8 {
    100
}

fn hex(s: &str) -> Option<[f32; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([((v >> 16) & 255) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32])
}

fn lum(p: &[u8]) -> f32 {
    (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0
}

fn sat(p: &[u8]) -> f32 {
    let mx = p[0].max(p[1]).max(p[2]) as f32;
    let mn = p[0].min(p[1]).min(p[2]) as f32;
    if mx > 0.0 { (mx - mn) / mx } else { 0.0 }
}

/// The four textures recolored: fill gradient from top to bottom color, team
/// part in one color, lines and disc colors, optional image inside the disc.
fn recolor(l: &[Layer; 4], s: &BoostStyle) -> Result<[Layer; 4], String> {
    let a = hex(&s.fill_a).unwrap_or([255.0, 170.0, 40.0]);
    let b = hex(&s.fill_b).unwrap_or([255.0, 90.0, 20.0]);
    let lines = hex(&s.lines);
    let bgc = hex(&s.bg);
    let bg_alpha = s.bg_alpha.min(100) as f32 / 100.0;
    let [bg, fill, tint, glow] = l.clone();

    let mut f = fill.clone();
    let mut max_l: f32 = 0.01;
    for p in f.rgba.chunks_exact(4) {
        if p[3] > 20 && sat(p) > 0.25 {
            max_l = max_l.max(lum(p));
        }
    }
    for y in 0..f.h {
        let t = 1.0 - y as f32 / (f.h - 1) as f32;
        for x in 0..f.w {
            let i = ((y * f.w + x) * 4) as usize;
            let p = &mut f.rgba[i..i + 4];
            if p[3] == 0 {
                continue;
            }
            if sat(p) > 0.25 {
                let k = (lum(p) / max_l).min(1.0) * 1.08;
                for c in 0..3 {
                    p[c] = ((b[c] + (a[c] - b[c]) * t) * k).min(255.0) as u8;
                }
            } else if let Some(lc) = lines {
                let k = lum(p);
                for c in 0..3 {
                    p[c] = (lc[c] * (0.35 + 0.75 * k)).min(255.0) as u8;
                }
            }
        }
    }

    let mut tp = tint.clone();
    if let Some(tc) = hex(&s.tint) {
        for p in tp.rgba.chunks_exact_mut(4) {
            if p[3] > 0 {
                let k = lum(p);
                for c in 0..3 {
                    p[c] = (tc[c] * k).min(255.0) as u8;
                }
            }
        }
    }

    let mut d = bg.clone();
    let image = match s.image.as_deref().filter(|p| !p.is_empty()) {
        Some(path) => Some(
            image::open(path)
                .map_err(|e| format!("Could not read that image: {e}"))?
                .resize_to_fill(d.w, d.h, image::imageops::FilterType::Lanczos3)
                .to_rgba8(),
        ),
        None => None,
    };
    let image_alpha = s.image_alpha.min(100) as f32 / 100.0;
    let (cx, cy) = (d.w as f32 / 2.0, d.h as f32 / 2.0);
    let radius = d.w as f32 * 0.36;
    for y in 0..d.h {
        for x in 0..d.w {
            let i = ((y * d.w + x) * 4) as usize;
            let p = &mut d.rgba[i..i + 4];
            if p[3] == 0 {
                continue;
            }
            let k = lum(p);
            if k > 0.18 {
                if let Some(lc) = lines {
                    for c in 0..3 {
                        p[c] = (lc[c] * (0.4 + 0.7 * k)).min(255.0) as u8;
                    }
                }
                continue;
            }
            if let Some(bc) = bgc {
                for c in 0..3 {
                    p[c] = (bc[c] * (0.35 + k * 2.0)).min(255.0) as u8;
                }
            }
            if let Some(img) = &image {
                let dist = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                if dist < radius {
                    let edge = ((radius - dist) / 6.0).min(1.0) * image_alpha;
                    let ip = img.get_pixel(x, y).0;
                    let ia = ip[3] as f32 / 255.0 * edge;
                    for c in 0..3 {
                        p[c] = (p[c] as f32 * (1.0 - ia) + ip[c] as f32 * ia) as u8;
                    }
                }
            }
            p[3] = (p[3] as f32 * bg_alpha).round() as u8;
        }
    }
    Ok([d, f, tp, glow])
}

/// A full meter for previews: disc, fill and its mirror (the game draws the
/// other half mirrored), team part.
fn composite(l: &[Layer; 4]) -> Vec<u8> {
    let (w, h) = (l[0].w, l[0].h);
    let mut o = vec![0u8; (w * h * 4) as usize];
    let mut over = |src: &Layer, mirror: bool| {
        if src.w != w || src.h != h {
            return;
        }
        for y in 0..h {
            for x in 0..w {
                let sx = if mirror { w - 1 - x } else { x };
                let s = ((y * w + sx) * 4) as usize;
                let dd = ((y * w + x) * 4) as usize;
                let a = src.rgba[s + 3] as f32 / 255.0;
                if a == 0.0 {
                    continue;
                }
                for c in 0..3 {
                    o[dd + c] = (src.rgba[s + c] as f32 * a + o[dd + c] as f32 * (1.0 - a)) as u8;
                }
                o[dd + 3] = (src.rgba[s + 3] as f32 + o[dd + 3] as f32 * (1.0 - a)).min(255.0) as u8;
            }
        }
    };
    over(&l[0], false);
    over(&l[1], false);
    over(&l[1], true);
    over(&l[2], false);
    o
}

fn png_data_url(w: u32, h: u32, rgba: Vec<u8>) -> Result<String, String> {
    use base64::Engine;
    let img = image::RgbaImage::from_raw(w, h, rgba).ok_or("bad image size")?;
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(buf.into_inner())))
}

/// Preview of a full meter: the game's own (`style` None) or recolored.
#[tauri::command]
pub fn boost_preview(style: Option<BoostStyle>) -> Result<String, String> {
    let l = stock_layers()?;
    let l = match style {
        Some(s) => recolor(&l, &s)?,
        None => l,
    };
    png_data_url(l[0].w, l[0].h, composite(&l))
}

/// Save the recolored meter as a library pack and use it.
#[tauri::command]
pub fn boost_apply_style(style: BoostStyle) -> Result<std::collections::BTreeMap<String, String>, String> {
    let l = recolor(&stock_layers()?, &style)?;
    let dir = crate::psynet::config_dir().join("boost_style");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut files = std::collections::BTreeMap::new();
    for ((code, _), layer) in TEXTURES.iter().zip(l) {
        let path = dir.join(format!("{code}.png"));
        image::RgbaImage::from_raw(layer.w, layer.h, layer.rgba)
            .ok_or("bad image size")?
            .save(&path)
            .map_err(|e| e.to_string())?;
        files.insert(code.to_string(), path.to_string_lossy().into_owned());
    }
    crate::custom_images::import_hud_images("boost".into(), "My colors".into(), files)
}
