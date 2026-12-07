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
    let safe_name = url_safe_name(new_name);
    let mut out = String::with_capacity(url.len() + safe_name.len());
    out.push_str(&url[..start]);
    out.push_str(&safe_name);
    out.push_str(&url[start + end_rel..]);
    Some(out)
}

/// The connect URL splits options on `?` and treats `#` as the portal, so a
/// name holding either reaches the server cut short. The fullwidth forms look
/// the same in game and leave the URL intact.
fn url_safe_name(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '?' => '\u{FF1F}',
            '#' => '\u{FF03}',
            c => c,
        })
        .collect()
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
mod tests {
    use super::*;

    fn build_synthetic_packet(url: &str) -> Vec<u8> {
        let mut w = BitWriter::default();
        w.write_int(12345, UID_BITS_MAX);
        w.write_int(777, MAX_PACKETID);

        // filler bunch before the login bunch
        w.write_bit(0);
        w.write_bit(0);
        w.write_bit(0);
        w.write_int(5, MAX_CHANNELS);
        let filler_bits = [1u8, 0, 1, 1, 0, 0, 1, 0, 1, 0, 1, 1];
        w.write_int(filler_bits.len() as u64, MAX_PACKET_BITS);
        w.write_raw_bits(&filler_bits);

        // login bunch: reliable+open control-channel bunch carrying the
        // connect URL as an FString, with a few extra non-byte-aligned bits
        // padded around it like the real wire.
        w.write_bit(0);
        w.write_bit(1);
        w.write_bit(1);
        w.write_bit(0);
        w.write_bit(1);
        w.write_int(0, MAX_CHANNELS);
        w.write_int(3, MAX_CHSEQ);
        w.write_int(1, CHTYPE_MAX);

        let field = build_fstring_field(url);
        let mut payload_bits_vec = vec![1u8, 1, 0];
        payload_bits_vec.extend_from_slice(&field);
        payload_bits_vec.extend_from_slice(&[0u8, 1, 0, 1]);
        w.write_int(payload_bits_vec.len() as u64, MAX_PACKET_BITS);
        w.write_raw_bits(&payload_bits_vec);

        // filler bunch after the login bunch, to prove downstream bits
        // move correctly regardless of the length delta.
        w.write_bit(0);
        w.write_bit(0);
        w.write_bit(0);
        w.write_int(9, MAX_CHANNELS);
        let filler2 = [0u8, 1, 1, 1, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 1, 0, 1, 1, 1, 0];
        w.write_int(filler2.len() as u64, MAX_PACKET_BITS);
        w.write_raw_bits(&filler2);

        w.finish_with_terminator()
    }

    fn decode_for_check(data: &[u8]) -> (u64, Vec<(usize, Vec<u8>)>) {
        let n = payload_bits(data).unwrap();
        let mut r = BitReader::new(data, n);
        let _uid = r.read_int(UID_BITS_MAX).unwrap();
        let packet_id = r.read_int(MAX_PACKETID).unwrap();
        let mut bunches = Vec::new();
        while r.pos < n {
            if r.read_bit().unwrap() != 0 {
                r.read_int(MAX_PACKETID).unwrap();
                continue;
            }
            let control = r.read_bit().unwrap();
            let open = if control != 0 { r.read_bit().unwrap() } else { 0 };
            let _close = if control != 0 { r.read_bit().unwrap() } else { 0 };
            let reliable = r.read_bit().unwrap();
            let ch = r.read_int(MAX_CHANNELS).unwrap();
            if reliable != 0 {
                r.read_int(MAX_CHSEQ).unwrap();
            }
            if reliable != 0 || open != 0 {
                r.read_int(CHTYPE_MAX).unwrap();
            }
            let bits = r.read_int(MAX_PACKET_BITS).unwrap() as usize;
            let payload = r.read_raw_bits(bits).unwrap();
            bunches.push((ch as usize, payload));
        }
        (packet_id, bunches)
    }

    fn extract_url(payload_bits_vec: &[u8]) -> Option<String> {
        let bytes = pack_bits_to_bytes(payload_bits_vec);
        find_name_field(&bytes, "").map(|(_, _, s)| s)
    }

    fn assert_round_trip(old_name: &str, new_name: &str) {
        let base_url = format!("127.0.0.1:7777?Name={}&SplitscreenCount=1", old_name);
        let packet = build_synthetic_packet(&base_url);

        let (pid0, bunches0) = decode_for_check(&packet);
        assert_eq!(pid0, 777);
        assert_eq!(
            bunches0.iter().find_map(|(_, p)| extract_url(p)).as_deref(),
            Some(base_url.as_str())
        );

        let patched = repoint_c2s_name(&packet, new_name).expect("should find and patch the login bunch");

        let (pid1, bunches1) = decode_for_check(&patched);
        assert_eq!(pid1, 777, "packet_id must be unchanged");
        assert_eq!(bunches1.len(), 3, "bunch count must be unchanged");
        assert_eq!(bunches1[0].0, 5, "unrelated bunch before the edit must be unchanged");
        assert_eq!(bunches1[2].0, 9, "unrelated bunch after the edit must be unchanged");

        let expected = format!("127.0.0.1:7777?Name={}&SplitscreenCount=1", new_name);
        assert_eq!(
            bunches1.iter().find_map(|(_, p)| extract_url(p)).as_deref(),
            Some(expected.as_str())
        );
    }

    #[test]
    fn question_mark_name_stays_one_option() {
        let url = "127.0.0.1:7777?Name=Bob&SplitscreenCount=1";
        let spliced = splice_name_in_url(url, "Bits (?) #1").unwrap();
        assert_eq!(spliced, "127.0.0.1:7777?Name=Bits (\u{FF1F}) \u{FF03}1&SplitscreenCount=1");
        assert_eq!(spliced.matches('?').count(), 1);

        let packet = build_synthetic_packet(url);
        let patched = repoint_c2s_name(&packet, "Bits (?)").expect("should patch");
        let (_, bunches) = decode_for_check(&patched);
        let field = pack_bits_to_bytes(&bunches[1].1[3..]);
        let save_num = i32::from_le_bytes(field[..4].try_into().unwrap());
        let expected = "127.0.0.1:7777?Name=Bits (\u{FF1F})&SplitscreenCount=1";
        let units: Vec<u16> = expected.encode_utf16().chain(std::iter::once(0)).collect();
        assert_eq!(save_num, -(units.len() as i32));
        let decoded: Vec<u16> = field[4..4 + units.len() * 2]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(decoded, units);
    }

    #[test]
    fn shorter_name() {
        assert_round_trip("Bob", "X");
    }

    #[test]
    fn longer_name() {
        assert_round_trip("Bob", "Alexandria");
    }

    #[test]
    fn much_longer_name_crosses_bit_width_threshold() {
        assert_round_trip("A", "ThisNameIsWayLongerThanTheOriginalOneHere123");
    }

    #[test]
    fn much_shorter_name() {
        assert_round_trip("ReallyLongOriginalPlayerNameHere", "Al");
    }

    #[test]
    fn identity_same_length() {
        assert_round_trip("Same", "Same");
    }

    #[test]
    fn no_login_bunch_returns_none() {
        let mut w = BitWriter::default();
        w.write_int(1, UID_BITS_MAX);
        w.write_int(42, MAX_PACKETID);
        w.write_bit(0);
        w.write_bit(0);
        w.write_bit(0);
        w.write_int(3, MAX_CHANNELS);
        let filler = [1u8, 0, 1, 0, 1, 0, 1, 0];
        w.write_int(filler.len() as u64, MAX_PACKET_BITS);
        w.write_raw_bits(&filler);
        let packet = w.finish_with_terminator();

        assert!(repoint_c2s_name(&packet, "Whatever").is_none());
    }
}
