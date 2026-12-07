/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Loadout codes (base64, bit-packed, versions 1-8) and `presets.data`
//! files (one `name<TAB>code` line per loadout).
//!
//! Code layout, bits read least significant first: version (6), size (10),
//! CRC (8: 0xFF xor every byte from the 4th up to `size`), then a
//! same-for-both-teams flag and one or two team loadouts. A team loadout is
//! an item count (4), per item slot (5), product ID (13, or 16 from version
//! 4), an optional paint (flag + 6), then optional custom colors.

use base64::Engine;
use serde::Serialize;

struct Bits<'a> {
    b: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn read(&mut self, n: usize) -> u32 {
        let mut v = 0u32;
        for i in 0..n {
            let byte = self.b.get(self.pos >> 3).copied().unwrap_or(0);
            v |= (((byte >> (self.pos & 7)) & 1) as u32) << i;
            self.pos += 1;
        }
        v
    }
    fn flag(&mut self) -> bool {
        self.read(1) == 1
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LoadoutItem {
    pub slot: u32,
    pub product_id: u32,
    /// Game paint ID (0 = none; 1 Crimson ... 18 Platinum).
    pub paint: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Loadout {
    pub version: u32,
    pub same_for_both: bool,
    pub blue: Vec<LoadoutItem>,
    pub orange: Vec<LoadoutItem>,
}

fn read_items(r: &mut Bits, version: u32) -> Vec<LoadoutItem> {
    let n = r.read(4);
    if n == 0 {
        r.read(4);
    }
    (0..n)
        .map(|_| {
            let slot = r.read(5);
            let product_id = r.read(if version >= 4 { 16 } else { 13 });
            let paint = if r.flag() { r.read(6) } else { 0 };
            LoadoutItem { slot, product_id, paint }
        })
        .collect()
}

fn skip_colors(r: &mut Bits) {
    if r.flag() {
        r.read(24);
        r.read(24);
    }
}

pub fn decode(code: &str) -> Result<Loadout, String> {
    let text: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if text.len() < 8 || !text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=') {
        return Err("Not a loadout code".into());
    }
    let buf = base64::engine::general_purpose::STANDARD
        .decode(&text)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(text.trim_end_matches('=')))
        .map_err(|_| "Not a loadout code".to_string())?;
    let mut r = Bits { b: &buf, pos: 0 };
    let version = r.read(6);
    let size = r.read(10) as usize;
    let crc = r.read(8);
    if !(1..=8).contains(&version) || size < 3 || size > buf.len() + 2 {
        return Err("Not a loadout code".into());
    }
    let mut c: u32 = 0xff;
    for i in 3..size {
        c ^= buf.get(i).copied().unwrap_or(0) as u32;
    }
    if c & 0xff != crc {
        return Err("The code is damaged (checksum failed)".into());
    }
    let same_for_both = r.flag();
    let blue = read_items(&mut r, version);
    skip_colors(&mut r);
    if version > 2 {
        r.read(6);
    }
    let orange = if same_for_both {
        blue.clone()
    } else {
        let items = read_items(&mut r, version);
        skip_colors(&mut r);
        items
    };
    Ok(Loadout { version, same_for_both, blue, orange })
}

#[derive(Debug, Clone, Serialize)]
pub struct NamedLoadout {
    pub name: String,
    pub code: String,
    pub loadout: Loadout,
}

/// Every loadout in a `presets.data` file. Separator lines and empty
/// loadouts are skipped.
pub fn parse_presets(text: &str) -> Vec<NamedLoadout> {
    text.lines()
        .filter_map(|line| {
            let (name, code) = line.rsplit_once('\t')?;
            let name = name.trim();
            if name.is_empty() || name.chars().all(|c| c == '=' || c == '-' || c == '_' || c == ' ') {
                return None;
            }
            let loadout = decode(code).ok()?;
            if loadout.blue.is_empty() && loadout.orange.is_empty() {
                return None;
            }
            Some(NamedLoadout { name: name.to_string(), code: code.trim().to_string(), loadout })
        })
        .collect()
}

#[tauri::command]
pub fn loadout_code_decode(code: String) -> Result<Loadout, String> {
    decode(&code)
}

#[tauri::command]
pub fn loadout_presets_import(path: String) -> Result<Vec<NamedLoadout>, String> {
    let meta = std::fs::metadata(&path).map_err(|e| format!("{path}: {e}"))?;
    if meta.len() > 4 * 1024 * 1024 {
        return Err("That file is too large to be a presets file".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not read that file: {e}"))?;
    let list = parse_presets(&text);
    if list.is_empty() {
        return Err("No loadouts found in that file".into());
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Default\tBAJKA/BCBAAA\r\n========================\tBAJKA/BCBAAA\r\nOctane- 20XX\txAqHCFwABAKlQUCYBRggADIArAIAAAAELgACgdIgIMwCDBAAHwEAAAAAAA==\r\nFennec - Anodized V1\tRAxGCvBCHMTAQmaAADgfEJhDgBaAAP9U70ABXoiDGFjIDBAA5wMCcwgw0goAgGYQAA==\r\n";

    #[test]
    fn reads_presets_file_and_skips_separators() {
        let list = parse_presets(SAMPLE);
        let names: Vec<_> = list.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Default", "Octane- 20XX", "Fennec - Anodized V1"]);
        assert_eq!(list[0].loadout.blue, [LoadoutItem { slot: 0, product_id: 4284, paint: 0 }]);
        let octane = &list[1].loadout;
        assert!(octane.blue.iter().any(|i| i.slot == 0 && i.product_id == 23), "Octane body: {:?}", octane.blue);
        assert!(octane.blue.iter().all(|i| i.paint <= 18));
    }

    #[test]
    fn rejects_damaged_codes() {
        assert!(decode("xAqHCFwABAKlQUCYBRggADIArAIAAAAELgACgdIgIMwCDBAAHwEAAAAAAB==").is_err());
        assert!(decode("hello").is_err());
    }
}
