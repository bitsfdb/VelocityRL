/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! The in-game clock, drawn here as a small picture: the game has no pixel
//! font, and drawing it ourselves gives a flat translucent tag with crisp text.
//! The picture is made at twice the size it is shown at, so the edges stay clean.
//! The text uses the game's own UI typeface, read from the installed game; if
//! that cannot be read, a common system face is used instead.

use crate::game_font::GameFont;
use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The picture is always this size; the tag sits against its right edge so the
/// game can place it without knowing how long the time is.
pub const WIDTH: u32 = 132;
pub const HEIGHT: u32 = 32;

const BOX: [f32; 4] = [175.0, 185.0, 190.0, 150.0];
const INK: [f32; 3] = [245.0, 247.0, 250.0];
const SHADOW: [f32; 3] = [15.0, 20.0, 30.0];
const PAD: f32 = 12.0;
const SIZE: f32 = 27.0;
const GAME_FACE: &str = "Bourgeois Medium";

static COOKED: Mutex<Option<PathBuf>> = Mutex::new(None);
static GAME_FONT: Mutex<Option<Arc<GameFont>>> = Mutex::new(None);

/// Tell the clock where the game's packages are.
pub fn set_game_dir(game_dir: &Path) {
    if let Ok(mut cooked) = COOKED.lock() {
        *cooked = crate::upk::palette::resolve_cooked_dir(game_dir).ok();
    }
}

fn load_game_font() -> Option<GameFont> {
    let cooked = COOKED.lock().ok()?.clone()?;
    let bytes = std::fs::read(cooked.join("GFX_Fonts_SF.upk")).ok()?;
    let keys = crate::upk::crypto::load_keys(include_str!("../resources/keys.txt"));
    let pkg = crate::upk::package::Package::open(&bytes, &keys).ok()?;
    pkg.exports
        .iter()
        .filter(|e| pkg.class_name(e.class) == "SwfMovie")
        .find_map(|e| GameFont::from_upk(&e.data, GAME_FACE))
}

/// The game's face once it has been read (tried again until it works).
fn game_font() -> Option<Arc<GameFont>> {
    let mut slot = GAME_FONT.lock().ok()?;
    if slot.is_none() {
        *slot = load_game_font().map(Arc::new);
    }
    slot.clone()
}

/// The fallback: Arial Narrow Bold when this PC has it, otherwise a bundled face.
fn system_font() -> &'static FontVec {
    static FONT: OnceLock<FontVec> = OnceLock::new();
    FONT.get_or_init(|| {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        std::fs::read(format!("{windir}\\Fonts\\ARIALNB.TTF"))
            .ok()
            .and_then(|bytes| FontVec::try_from_vec(bytes).ok())
            .unwrap_or_else(|| {
                FontVec::try_from_vec(include_bytes!("../../resources/fonts/Roboto-Medium.ttf").to_vec())
                    .expect("bundled font is valid")
            })
    })
}

type Pixels = Vec<[f32; 4]>;

/// The flat tag, reaching `box_width` in from the right edge.
fn tag(box_width: f32) -> Pixels {
    let left = (WIDTH as f32 - box_width).ceil() as usize;
    let mut px = vec![[0.0f32; 4]; (WIDTH * HEIGHT) as usize];
    for y in 0..HEIGHT as usize {
        for x in left..WIDTH as usize {
            px[y * WIDTH as usize + x] = [BOX[0], BOX[1], BOX[2], BOX[3] / 255.0];
        }
    }
    px
}

/// Lay one pixel of ink (straight alpha) over the tag.
fn ink(px: &mut Pixels, x: i32, y: i32, coverage: f32, colour: [f32; 3]) {
    if x < 0 || y < 0 || x >= WIDTH as i32 || y >= HEIGHT as i32 {
        return;
    }
    let dst = &mut px[y as usize * WIDTH as usize + x as usize];
    let over = coverage.clamp(0.0, 1.0);
    let alpha = over + dst[3] * (1.0 - over);
    for k in 0..3 {
        dst[k] = (colour[k] * over + dst[k] * dst[3] * (1.0 - over)) / alpha.max(f32::EPSILON);
    }
    dst[3] = alpha;
}

fn encode(px: &Pixels) -> Option<Vec<u8>> {
    let mut img = image::RgbaImage::new(WIDTH, HEIGHT);
    for (i, p) in px.iter().enumerate() {
        img.put_pixel(
            (i as u32) % WIDTH,
            (i as u32) / WIDTH,
            image::Rgba([p[0].round() as u8, p[1].round() as u8, p[2].round() as u8, (p[3] * 255.0).round() as u8]),
        );
    }
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn render_game(font: &GameFont, text: &str) -> Option<Vec<u8>> {
    let mut size = SIZE;
    let mut width: f32 = text.chars().map(|c| font.advance(c, size)).sum();
    let room = WIDTH as f32 - PAD * 2.0;
    if width > room {
        size *= room / width;
        width = room;
    }
    let mut px = tag(width + PAD * 2.0);
    let baseline = (HEIGHT as f32 + font.digit_height(size)) / 2.0;
    let mut pen = WIDTH as f32 - PAD - width;
    for c in text.chars() {
        // A soft shadow and slightly heavier strokes: the face is thin and the
        // tag is light, so plain text would be hard to read.
        font.draw(c, size, pen + 1.5, baseline + 1.5, |x, y, coverage| ink(&mut px, x, y, coverage * 0.55, SHADOW));
        font.draw(c, size, pen, baseline, |x, y, coverage| ink(&mut px, x, y, coverage, INK));
        font.draw(c, size, pen + 0.9, baseline, |x, y, coverage| ink(&mut px, x, y, coverage, INK));
        pen += font.advance(c, size);
    }
    encode(&px)
}

fn render_system(text: &str) -> Option<Vec<u8>> {
    let font = system_font();
    let mut size = SIZE;
    let width_at = |size: f32| -> f32 {
        let scaled = font.as_scaled(PxScale::from(size));
        text.chars().map(|c| scaled.h_advance(scaled.glyph_id(c))).sum()
    };
    let mut width = width_at(size);
    let room = WIDTH as f32 - PAD * 2.0;
    if width > room {
        size *= room / width;
        width = room;
    }
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let mut px = tag(width + PAD * 2.0);
    let zero = font.outline_glyph(scaled.glyph_id('0').with_scale_and_position(scale, point(0.0, 0.0)))?;
    let baseline = (HEIGHT as f32 - zero.px_bounds().min.y) / 2.0;
    let mut pen = WIDTH as f32 - PAD - width;
    let mut previous = None;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(prev) = previous {
            pen += scaled.kern(prev, id);
        }
        if let Some(outline) = font.outline_glyph(id.with_scale_and_position(scale, point(pen, baseline))) {
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| ink(&mut px, bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, coverage, INK));
        }
        pen += scaled.h_advance(id);
        previous = Some(id);
    }
    encode(&px)
}

/// PNG of the tag showing `text` ("11:37 PM" or "23:37"), or None for anything
/// that is not a time.
pub fn render(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || text.len() > 8 || !text.chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | ' ' | 'A' | 'P' | 'M')) {
        return None;
    }
    match game_font() {
        Some(font) => render_game(&font, text).or_else(|| render_system(text)),
        None => render_system(text),
    }
}

#[cfg(test)]
mod tests {
    use super::render;

    #[test]
    fn times_render_and_junk_does_not() {
        assert!(render("11:37 PM").is_some());
        assert!(render("23:37").is_some());
        assert!(render("hello").is_none());
        assert!(render("").is_none());
    }
}
