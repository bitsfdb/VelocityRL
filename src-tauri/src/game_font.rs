/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Reads the glyph shapes of the game's own UI fonts (stored as Flash
//! DefineFont3 records inside `GFX_Fonts_SF.upk`) so text can be drawn in the
//! game's typeface. The font is read from the player's installed game at run
//! time; it is never copied or shipped.

use std::collections::HashMap;

/// DefineFont3 glyph coordinates: 1024 em units, stored in twentieths.
const EM: f32 = 20480.0;

struct Glyph {
    advance: f32,
    /// Closed outlines in em units, x right, y down, baseline at 0.
    contours: Vec<Vec<(f32, f32)>>,
}

pub struct GameFont {
    glyphs: HashMap<u16, Glyph>,
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn bit(&mut self) -> Option<bool> {
        let byte = *self.data.get(self.pos / 8)?;
        let bit = (byte >> (7 - self.pos % 8)) & 1 == 1;
        self.pos += 1;
        Some(bit)
    }
    fn ub(&mut self, n: u32) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 1) | u32::from(self.bit()?);
        }
        Some(v)
    }
    fn sb(&mut self, n: u32) -> Option<i32> {
        if n == 0 {
            return Some(0);
        }
        let v = self.ub(n)? as i32;
        Some(if v >> (n - 1) & 1 == 1 { v - (1 << n) } else { v })
    }
}

fn u16_at(d: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?) as usize)
}
fn u32_at(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn parse_shape(d: &[u8], at: usize) -> Option<Vec<Vec<(f32, f32)>>> {
    let mut r = Bits { data: d, pos: at * 8 };
    let fill_bits = r.ub(4)?;
    let line_bits = r.ub(4)?;
    let (mut x, mut y) = (0i32, 0i32);
    let mut contours: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut current: Vec<(f32, f32)> = Vec::new();
    let pt = |x: i32, y: i32| (x as f32 / EM, y as f32 / EM);
    loop {
        if r.bit()? {
            if r.bit()? {
                // Straight edge.
                let n = r.ub(4)? + 2;
                if r.bit()? {
                    x += r.sb(n)?;
                    y += r.sb(n)?;
                } else if r.bit()? {
                    y += r.sb(n)?;
                } else {
                    x += r.sb(n)?;
                }
                current.push(pt(x, y));
            } else {
                // Quadratic curve, flattened.
                let n = r.ub(4)? + 2;
                let (cx, cy) = (x + r.sb(n)?, y + r.sb(n)?);
                let (ax, ay) = (cx + r.sb(n)?, cy + r.sb(n)?);
                const STEPS: i32 = 8;
                for s in 1..=STEPS {
                    let t = s as f32 / STEPS as f32;
                    let u = 1.0 - t;
                    let px = u * u * x as f32 + 2.0 * u * t * cx as f32 + t * t * ax as f32;
                    let py = u * u * y as f32 + 2.0 * u * t * cy as f32 + t * t * ay as f32;
                    current.push((px / EM, py / EM));
                }
                x = ax;
                y = ay;
            }
        } else {
            let new_styles = r.bit()?;
            let line = r.bit()?;
            let fill1 = r.bit()?;
            let fill0 = r.bit()?;
            let move_to = r.bit()?;
            if !(new_styles || line || fill1 || fill0 || move_to) {
                break;
            }
            if move_to {
                if current.len() > 2 {
                    contours.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
                let n = r.ub(5)?;
                x = r.sb(n)?;
                y = r.sb(n)?;
                current.push(pt(x, y));
            }
            if fill0 {
                r.ub(fill_bits)?;
            }
            if fill1 {
                r.ub(fill_bits)?;
            }
            if line {
                r.ub(line_bits)?;
            }
            if new_styles {
                return None; // not used by font glyphs
            }
        }
    }
    if current.len() > 2 {
        contours.push(current);
    }
    Some(contours)
}

fn parse_font(d: &[u8], at: usize) -> Option<(String, HashMap<u16, Glyph>)> {
    let flags = *d.get(at + 2)?;
    let (wide_offsets, wide_codes, has_layout) = (flags & 0x08 != 0, flags & 0x04 != 0, flags & 0x80 != 0);
    let name_len = *d.get(at + 4)? as usize;
    let name = String::from_utf8_lossy(d.get(at + 5..at + 5 + name_len)?).trim_end_matches('\0').to_string();
    let mut p = at + 5 + name_len;
    let count = u16_at(d, p)?;
    p += 2;
    let table = p;
    let read = |i: usize| if wide_offsets { u32_at(d, table + i * 4) } else { u16_at(d, table + i * 2) };
    let code_offset = read(count)?;
    let codes_at = table + code_offset;
    let mut offsets = Vec::with_capacity(count);
    for i in 0..count {
        offsets.push(table + read(i)?);
    }
    let mut codes = Vec::with_capacity(count);
    for i in 0..count {
        codes.push(if wide_codes { u16_at(d, codes_at + i * 2)? as u16 } else { *d.get(codes_at + i)? as u16 });
    }
    // After the code table: ascent, descent, leading, advances.
    let mut advances = vec![0f32; count];
    if has_layout {
        let adv = codes_at + count * if wide_codes { 2 } else { 1 } + 6;
        for (i, a) in advances.iter_mut().enumerate() {
            let raw = u16_at(d, adv + i * 2)? as u16 as i16;
            *a = f32::from(raw) / EM;
        }
    }
    let mut glyphs = HashMap::new();
    for i in 0..count {
        let contours = parse_shape(d, offsets[i]).unwrap_or_default();
        glyphs.insert(codes[i], Glyph { advance: advances[i], contours });
    }
    Some((name, glyphs))
}

impl GameFont {
    /// The face called `face` (for example "Bourgeois Medium") from the bytes of
    /// `GFX_Fonts_SF.upk`.
    pub fn from_upk(upk: &[u8], face: &str) -> Option<GameFont> {
        let mut from = 0;
        while let Some(rel) = upk[from..].windows(4).position(|w| w == b"GFX\x14") {
            let start = from + rel;
            from = start + 4;
            let Some(length) = u32_at(upk, start + 4) else { continue };
            if length < 64 || start + 8 + length > upk.len() {
                continue;
            }
            let body = &upk[start + 8..start + 8 + length];
            if let Some(font) = Self::from_movie(body, face) {
                return Some(font);
            }
        }
        None
    }

    fn from_movie(b: &[u8], face: &str) -> Option<GameFont> {
        let mut p = ((5 + (b[0] >> 3) as usize * 4 + 7) / 8) + 4;
        while p + 2 <= b.len() {
            let h = u16_at(b, p)?;
            let (tag, mut l) = (h >> 6, h & 63);
            let mut q = p + 2;
            if l == 63 {
                l = u32_at(b, q)?;
                q += 4;
            }
            if tag == 75 {
                if let Some((name, glyphs)) = parse_font(b, q) {
                    if name == face {
                        return Some(GameFont { glyphs });
                    }
                }
            }
            p = q + l;
        }
        None
    }

    pub fn advance(&self, c: char, size: f32) -> f32 {
        self.glyphs.get(&(c as u16)).map_or(0.0, |g| g.advance * size)
    }

    /// Height of a digit above the baseline, in pixels.
    pub fn digit_height(&self, size: f32) -> f32 {
        self.glyphs
            .get(&('0' as u16))
            .map(|g| g.contours.iter().flatten().map(|p| -p.1).fold(0.0, f32::max) * size)
            .unwrap_or(size * 0.7)
    }

    /// Calls `put(x, y, coverage)` for every pixel the glyph touches.
    pub fn draw(&self, c: char, size: f32, pen_x: f32, baseline: f32, mut put: impl FnMut(i32, i32, f32)) {
        let Some(g) = self.glyphs.get(&(c as u16)) else { return };
        let polys: Vec<Vec<(f32, f32)>> = g
            .contours
            .iter()
            .map(|c| c.iter().map(|p| (pen_x + p.0 * size, baseline + p.1 * size)).collect())
            .collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in polys.iter().flatten() {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        if x0 > x1 {
            return;
        }
        const N: i32 = 4;
        for py in y0.floor() as i32..=y1.ceil() as i32 {
            for px in x0.floor() as i32..=x1.ceil() as i32 {
                let mut inside = 0;
                for sy in 0..N {
                    for sx in 0..N {
                        let (fx, fy) = (px as f32 + (sx as f32 + 0.5) / N as f32, py as f32 + (sy as f32 + 0.5) / N as f32);
                        let mut winding = 0;
                        for poly in &polys {
                            for i in 0..poly.len() {
                                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                                if (a.1 <= fy) != (b.1 <= fy) {
                                    let t = (fy - a.1) / (b.1 - a.1);
                                    if a.0 + t * (b.0 - a.0) > fx {
                                        winding += if b.1 > a.1 { 1 } else { -1 };
                                    }
                                }
                            }
                        }
                        if winding != 0 {
                            inside += 1;
                        }
                    }
                }
                if inside > 0 {
                    put(px, py, inside as f32 / (N * N) as f32);
                }
            }
        }
    }
}
