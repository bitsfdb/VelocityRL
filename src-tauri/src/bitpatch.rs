/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */

//! Bit-accurate UE3 bunch editing: rewrites the C2S connect-URL `?Name=`
//! FString at any length and re-serializes the packet downstream of it.

pub struct BitReader<'a> {
    data: &'a [u8],
    num_bits: usize,
    pub pos: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8], num_bits: usize) -> Self {
        Self { data, num_bits, pos: 0 }
    }

    fn read_bit(&mut self) -> Option<u8> {
        if self.pos >= self.num_bits {
            return None;
        }
        let byte = self.data[self.pos >> 3];
        let bit = (byte >> (self.pos & 7)) & 1;
        self.pos += 1;
        Some(bit)
    }

    fn read_int(&mut self, value_max: u64) -> Option<u64> {
        let mut value: u64 = 0;
        let mut mask: u64 = 1;
        while value.wrapping_add(mask) < value_max && mask != 0 {
            if self.read_bit()? != 0 {
                value |= mask;
            }
            mask <<= 1;
        }
        Some(value)
    }

    fn read_raw_bits(&mut self, n: usize) -> Option<Vec<u8>> {
        (0..n).map(|_| self.read_bit()).collect()
    }
}

#[derive(Default)]
struct BitWriter {
    bits: Vec<u8>,
}

impl BitWriter {
    fn write_bit(&mut self, b: u8) {
        self.bits.push(b & 1);
    }

    fn write_int(&mut self, value: u64, value_max: u64) {
        let mut remaining = value;
        let mut mask: u64 = 1;
        let mut acc: u64 = 0;
        while acc.wrapping_add(mask) < value_max && mask != 0 {
            let bit = (remaining & 1) as u8;
            self.write_bit(bit);
            if bit != 0 {
                acc |= mask;
            }
            remaining >>= 1;
            mask <<= 1;
        }
    }

    fn write_raw_bits(&mut self, bits: &[u8]) {
        self.bits.extend_from_slice(bits);
    }

    fn append_reader_bits(&mut self, r: &mut BitReader, n: usize) -> Option<()> {
        for _ in 0..n {
            self.write_bit(r.read_bit()?);
        }
        Some(())
    }

    /// Pack to bytes with the stock UE3 trailing-sentinel convention: a '1'
    /// bit marking true end-of-data, then zero-padded to the next byte.
    fn finish_with_terminator(mut self) -> Vec<u8> {
        self.write_bit(1);
        while self.bits.len() % 8 != 0 {
            self.write_bit(0);
        }
        let mut out = vec![0u8; self.bits.len() / 8];
        for (i, b) in self.bits.iter().enumerate() {
            if *b != 0 {
                out[i >> 3] |= 1 << (i & 7);
            }
        }
        out
    }
}

/// Recover the real bit length of a packet via the trailing sentinel-1
/// convention.
fn payload_bits(data: &[u8]) -> Option<usize> {
    let last = *data.last()?;
    if last == 0 {
        return None;
    }
    let hb = 7 - last.leading_zeros() as usize;
    Some((data.len() - 1) * 8 + hb)
}

const MAX_PACKETID: u64 = 16384;
const MAX_CHANNELS: u64 = 2048;
const MAX_CHSEQ: u64 = 1024;
const CHTYPE_MAX: u64 = 8;
const MAX_PACKET_BITS: u64 = 512 * 8;
const UID_BITS_MAX: u64 = 1 << 24;

struct BunchLoc {
    bdb_field_start: usize,
    payload_start: usize,
    bits: usize,
}

/// Walk the packet with the verified stock bunch-header layout, collecting
/// just the bit offsets we need (no semantic decoding beyond consuming the
/// right number of bits for each field).
fn locate_bunches(data: &[u8]) -> Option<(usize, Vec<BunchLoc>)> {
    let n = payload_bits(data)?;
    let mut r = BitReader::new(data, n);
    let _uid = r.read_int(UID_BITS_MAX)?;
    let _packet_id = r.read_int(MAX_PACKETID)?;
    let mut out = Vec::new();
    while r.pos < n {
        if r.read_bit()? != 0 {
            r.read_int(MAX_PACKETID)?;
            continue;
        }
        let control = r.read_bit()?;
        let open = if control != 0 { r.read_bit()? } else { 0 };
        let _close = if control != 0 { r.read_bit()? } else { 0 };
        let reliable = r.read_bit()?;
        r.read_int(MAX_CHANNELS)?;
        if reliable != 0 {
            r.read_int(MAX_CHSEQ)?;
        }
        if reliable != 0 || open != 0 {
            r.read_int(CHTYPE_MAX)?;
        }
        let bdb_field_start = r.pos;
        let bits = r.read_int(MAX_PACKET_BITS)? as usize;
        let payload_start = r.pos;
        if payload_start + bits > n {
            return None;
        }
        out.push(BunchLoc { bdb_field_start, payload_start, bits });
        r.pos += bits;
    }
    Some((n, out))
}

fn pack_bits_to_bytes(bits: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; bits.len().div_ceil(8)];
    for (i, b) in bits.iter().enumerate() {
        if *b != 0 {
            out[i >> 3] |= 1 << (i & 7);
        }
    }
    out
}

/// Find a length-prefixed, NUL-terminated, printable FString in `payload`
/// whose content contains `needle`.
fn find_name_field(payload: &[u8], needle: &str) -> Option<(usize, usize, String)> {
    let total_bits = payload.len() * 8;
    if total_bits < 32 {
        return None;
    }
    for start in 0..(total_bits - 32) {
        let mut rr = BitReader::new(payload, total_bits);
        rr.pos = start;
        let raw = rr.read_int(1u64 << 32)? as u32;
        let save_num = raw as i32;
        if save_num <= 0 || save_num > 512 {
            continue;
        }
        let n_chars = save_num as usize;
        if rr.pos + n_chars * 8 > total_bits {
            continue;
        }
        let mut bytes = Vec::with_capacity(n_chars);
        for _ in 0..n_chars {
            let mut b = 0u8;
            for i in 0..8 {
                if rr.read_bit()? != 0 {
                    b |= 1 << i;
                }
            }
            bytes.push(b);
        }
        if bytes[n_chars - 1] != 0 {
            continue;
        }
        if !bytes[..n_chars - 1].iter().all(|&b| (0x20..0x7f).contains(&b)) {
            continue;
        }
        let s = String::from_utf8_lossy(&bytes[..n_chars - 1]).to_string();
        if s.contains(needle) {
            return Some((start, 32 + n_chars * 8, s));
        }
    }
    None
}

/// Replace the `?Name=<value>` value inside a decoded connect-URL string
/// with `new_name`, of any length, without needing to already know the
/// current value. The value runs up to the next `?`, `&`, `/`, or end of
/// string, matching how the rest of the URL's query values are delimited.
fn splice_name_in_url(url: &str, new_name: &str) -> Option<String> {
    let marker = "?Name=";
    let start = url.find(marker)? + marker.len();
    let rest = &url[start..];
    let end_rel = rest
        .find(|c: char| c == '?' || c == '&' || c == '/')
        .unwrap_or(rest.len());
    let encoded = encode_url_option(new_name);
    if percent_decode(&rest[..end_rel]) == new_name || rest[..end_rel] == encoded {
        return None;
    }
    let mut out = String::with_capacity(url.len() + encoded.len());
    out.push_str(&url[..start]);
    out.push_str(&encoded);
    out.push_str(&url[start + end_rel..]);
    Some(out)
}

/// A raw space or delimiter ends the option early in the game's URL parser,
/// and the server then falls back to the name "Player".
fn encode_url_option(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            ' ' | ':' | '?' | '&' | '/' | '#' | '=' | '%' | '"' => {
                out.push_str(&format!("%{:02X}", c as u32));
            }
            _ => out.push(c),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Build the raw FString field bits for an arbitrary string: a positive
/// SaveNum with ANSI bytes when it is plain ASCII, otherwise a negative
/// SaveNum with UTF-16LE code units. Both end with a NUL.
fn build_fstring_field(s: &str) -> Vec<u8> {
    let (save_num, bytes): (u32, Vec<u8>) = if s.is_ascii() {
        let mut bytes = s.as_bytes().to_vec();
        bytes.push(0);
        (bytes.len() as u32, bytes)
    } else {
        let mut units: Vec<u16> = s.encode_utf16().collect();
        units.push(0);
        let bytes = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        ((-(units.len() as i32)) as u32, bytes)
    };
    let mut w = BitWriter::default();
    for i in 0..32 {
        w.write_bit(((save_num >> i) & 1) as u8);
    }
    for byte in bytes {
        for i in 0..8 {
            w.write_bit((byte >> i) & 1);
        }
    }
    w.bits
}

/// Find the C2S login bunch's connect-URL `?Name=` field and rewrite it to
/// `new_name` (any length), re-serializing the bunch's `BunchDataBits`
/// length field and every bit downstream of the edit so the rest of the
/// packet (including any other bunches after it) stays bit-exact.
///
/// Returns `None` if no bunch in this packet carries a `?Name=` connect URL
/// (e.g. this isn't a login packet, or the packet doesn't decode cleanly) -
/// callers should treat that as "nothing to patch here", not an error.
pub fn repoint_c2s_name(data: &[u8], new_name: &str) -> Option<Vec<u8>> {
    if new_name.is_empty() {
        return None;
    }
    let (n, bunches) = locate_bunches(data)?;

    let mut hit: Option<(&BunchLoc, usize, usize, String)> = None;
    for b in &bunches {
        let mut br = BitReader::new(data, n);
        br.pos = b.payload_start;
        let payload = br.read_raw_bits(b.bits)?;
        let payload_bytes = pack_bits_to_bytes(&payload);
        if let Some((field_start, field_len, full_url)) = find_name_field(&payload_bytes, "?Name=") {
            hit = Some((b, field_start, field_len, full_url));
            break;
        }
    }
    let (b, field_start_in_payload, field_len_in_payload, full_url) = hit?;

    let new_url = splice_name_in_url(&full_url, new_name)?;
    let new_field_bits = build_fstring_field(&new_url);

    let delta: i64 = new_field_bits.len() as i64 - field_len_in_payload as i64;
    let new_bunch_bits = (b.bits as i64 + delta) as u64;
    if new_bunch_bits >= MAX_PACKET_BITS {
        return None;
    }

    let mut r = BitReader::new(data, n);
    let mut w = BitWriter::default();

    r.pos = 0;
    w.append_reader_bits(&mut r, b.bdb_field_start)?;

    r.pos = b.bdb_field_start;
    let _old_bdb = r.read_int(MAX_PACKET_BITS)?;
    w.write_int(new_bunch_bits, MAX_PACKET_BITS);

    r.pos = b.payload_start;
    w.append_reader_bits(&mut r, field_start_in_payload)?;

    w.write_raw_bits(&new_field_bits);

    r.pos = b.payload_start + field_start_in_payload + field_len_in_payload;
    let suffix_len = b.payload_start + b.bits - r.pos;
    w.append_reader_bits(&mut r, suffix_len)?;

    debug_assert_eq!(r.pos, b.payload_start + b.bits);
    let remaining = n - r.pos;
    w.append_reader_bits(&mut r, remaining)?;

    Some(w.finish_with_terminator())
}

#[cfg(test)]
#[path = "../local_tests/bitpatch/tests.rs"]
mod tests;
