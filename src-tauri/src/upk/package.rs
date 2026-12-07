/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Whole-package read and write for cooked Rocket League packages.
//!
//! File layout: [plain summary][names + imports + exports + chunk table,
//! AES-encrypted][padding][zlib chunks]. Decompressed, the chunks start at the
//! depends offset, where the export data begins (cooked packages carry no
//! depends table). `open` loads every table and every export's data; `write`
//! lays them out again with fresh offsets, chunks and encryption, so exports
//! can be added, removed or resized.

use super::{compression, crypto, parser};
use std::io;

const CHUNK_TARGET: usize = 2 * 1024 * 1024;

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

fn i32_at(d: &[u8], o: usize) -> io::Result<i32> {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| bad("truncated package"))
}
fn i64_at(d: &[u8], o: usize) -> io::Result<i64> {
    d.get(o..o + 8).map(|b| i64::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| bad("truncated package"))
}
fn put_i32(d: &mut [u8], o: usize, v: i32) {
    d[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_i64(d: &mut [u8], o: usize, v: i64) {
    d[o..o + 8].copy_from_slice(&v.to_le_bytes());
}

#[derive(Clone, Debug)]
pub struct Name {
    pub text: String,
    /// Serialized entry (FString + 8 flag bytes), kept as read.
    raw: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Import {
    pub class_package: [i32; 2],
    pub class_name: [i32; 2],
    pub outer: i32,
    pub name: [i32; 2],
}

#[derive(Clone, Debug)]
pub struct Export {
    pub class: i32,
    pub super_: i32,
    pub outer: i32,
    pub name: [i32; 2],
    pub archetype: i32,
    pub object_flags: [u8; 8],
    pub export_flags: i32,
    pub net_objects: Vec<i32>,
    pub guid: [u8; 16],
    pub package_flags: i32,
    pub data: Vec<u8>,
    /// Bytes between this export's data and the next one's, kept as read.
    gap: Vec<u8>,
}

pub struct Package {
    head: Vec<u8>,
    key: [u8; 32],
    stride: usize,
    /// Offset of NameCount in the summary; the next seven i32 follow it.
    counts_pos: usize,
    gens_pos: usize,
    gens: i32,
    meta_pos: usize,
    garbage: Vec<u8>,
    pre_data: Vec<u8>,
    order: Vec<usize>,
    pub names: Vec<Name>,
    pub imports: Vec<Import>,
    pub exports: Vec<Export>,
}

fn read_name(d: &[u8], o: usize) -> io::Result<(String, usize)> {
    let len = i32_at(d, o)?;
    let (text, end) = if len >= 0 {
        let n = len as usize;
        let b = d.get(o + 4..o + 4 + n).ok_or_else(|| bad("truncated name"))?;
        (String::from_utf8_lossy(b.strip_suffix(&[0]).unwrap_or(b)).into_owned(), o + 4 + n)
    } else {
        let n = (-(len as i64)) as usize;
        let b = d.get(o + 4..o + 4 + n * 2).ok_or_else(|| bad("truncated name"))?;
        let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
        (String::from_utf16_lossy(&units), o + 4 + n * 2)
    };
    Ok((text, end + 8))
}

impl Package {
    /// Open a cooked package, trying each key until the chunk table decodes.
    pub fn open(file: &[u8], keys: &[[u8; 32]]) -> io::Result<Package> {
        let (summary, meta) = parser::parse_prefix(file)?;
        let no = summary.name_offset as usize;
        let enc_size = (summary.total_header_size - meta.garbage_size - summary.name_offset) as usize;
        let enc_len = (enc_size + 15) & !15;
        let enc = file.get(no..no + enc_len).ok_or_else(|| bad("encrypted header out of range"))?;
        let key = crypto::find_valid_key(enc, summary.depends_offset, meta.compressed_chunks_offset, keys)
            .or_else(|| crypto::find_valid_key_relaxed(enc, meta.compressed_chunks_offset, keys))
            .ok_or_else(|| bad("no AES key for this package"))?;
        let plain = crypto::decrypt_ecb(&key, enc);
        let (stride, chunks) = parser::parse_chunks_with_stride(&plain, meta.compressed_chunks_offset)?;

        let end = chunks.iter().map(|c| c.uncompressed_offset as usize + c.uncompressed_size as usize).max().unwrap_or(0);
        let mut data = vec![0u8; end.max(no + plain.len())];
        data[no..no + plain.len()].copy_from_slice(&plain);
        for c in &chunks {
            let start = c.compressed_offset as usize;
            let payload = file.get(start..start + c.compressed_size as usize).ok_or_else(|| bad("chunk out of range"))?;
            let raw = compression::decompress_chunk(payload)?;
            let at = c.uncompressed_offset as usize;
            data[at..at + raw.len()].copy_from_slice(&raw);
        }

        let folder_len = i32_at(file, 12)?;
        let folder = if folder_len >= 0 { folder_len as usize } else { (-(folder_len as i64)) as usize * 2 };
        let counts_pos = 16 + folder + 4;
        let gens_count_pos = counts_pos + 11 * 4 + 16;
        let gens = i32_at(file, gens_count_pos)?;
        let gens_pos = gens_count_pos + 4;
        let meta_pos = meta.meta_file_offset;

        let mut o = no;
        let mut names = Vec::with_capacity(summary.name_count as usize);
        for _ in 0..summary.name_count {
            let (text, next) = read_name(&data, o)?;
            names.push(Name { text, raw: data[o..next].to_vec() });
            o = next;
        }
        if o != summary.import_offset as usize {
            return Err(bad("package tables in an unexpected order"));
        }
        let mut imports = Vec::with_capacity(summary.import_count as usize);
        for _ in 0..summary.import_count {
            imports.push(Import {
                class_package: [i32_at(&data, o)?, i32_at(&data, o + 4)?],
                class_name: [i32_at(&data, o + 8)?, i32_at(&data, o + 12)?],
                outer: i32_at(&data, o + 16)?,
                name: [i32_at(&data, o + 20)?, i32_at(&data, o + 24)?],
            });
            o += 28;
        }
        if o != summary.export_offset as usize {
            return Err(bad("package tables in an unexpected order"));
        }
        let mut exports = Vec::with_capacity(summary.export_count as usize);
        let mut spans = Vec::with_capacity(summary.export_count as usize);
        for _ in 0..summary.export_count {
            let class = i32_at(&data, o)?;
            let super_ = i32_at(&data, o + 4)?;
            let outer = i32_at(&data, o + 8)?;
            let name = [i32_at(&data, o + 12)?, i32_at(&data, o + 16)?];
            let archetype = i32_at(&data, o + 20)?;
            let object_flags: [u8; 8] = data[o + 24..o + 32].try_into().unwrap();
            let size = i32_at(&data, o + 32)?;
            let off = i64_at(&data, o + 36)?;
            let export_flags = i32_at(&data, o + 44)?;
            let net_count = i32_at(&data, o + 48)?;
            if !(0..=1 << 20).contains(&net_count) {
                return Err(bad("export table not recognized"));
            }
            let mut net_objects = Vec::with_capacity(net_count as usize);
            for k in 0..net_count as usize {
                net_objects.push(i32_at(&data, o + 52 + 4 * k)?);
            }
            let p = o + 52 + 4 * net_count as usize;
            let guid: [u8; 16] = data.get(p..p + 16).ok_or_else(|| bad("truncated export table"))?.try_into().unwrap();
            let package_flags = i32_at(&data, p + 16)?;
            o = p + 20;
            spans.push((size.max(0) as usize, off.max(0) as usize));
            exports.push(Export {
                class, super_, outer, name, archetype, object_flags, export_flags, net_objects, guid, package_flags,
                data: Vec::new(),
                gap: Vec::new(),
            });
        }
        let dep = summary.depends_offset as usize;
        if o != dep {
            return Err(bad("export table not recognized"));
        }
        let mut order: Vec<usize> = (0..exports.len()).filter(|&i| spans[i].0 > 0).collect();
        order.sort_by_key(|&i| spans[i].1);
        let first = order.first().map(|&i| spans[i].1).unwrap_or(dep);
        if first < dep || first > data.len() {
            return Err(bad("export data above the tables"));
        }
        let pre_data = data[dep..first].to_vec();
        for (k, &i) in order.iter().enumerate() {
            let (size, off) = spans[i];
            if off + size > data.len() {
                return Err(bad("export outside the package"));
            }
            let next = order.get(k + 1).map(|&j| spans[j].1).unwrap_or(data.len());
            if next < off + size {
                return Err(bad("overlapping exports"));
            }
            exports[i].data = data[off..off + size].to_vec();
            exports[i].gap = data[off + size..next].to_vec();
        }

        let enc_end = no + enc_len;
        let hsize = summary.total_header_size as usize;
        let tail = file.get(enc_end..hsize).unwrap_or(&[]);
        let gsize = meta.garbage_size.max(0) as usize;
        let mut garbage = vec![0u8; gsize.saturating_sub(tail.len())];
        garbage.extend_from_slice(tail);

        Ok(Package {
            head: file[..no].to_vec(),
            key,
            stride,
            counts_pos,
            gens_pos,
            gens,
            meta_pos,
            garbage,
            pre_data,
            order,
            names,
            imports,
            exports,
        })
    }

    /// AES key the package was read with (each package has its own).
    pub fn key(&self) -> [u8; 32] {
        self.key
    }

    /// Encrypt on write with another package's key, so the result can be
    /// saved under that package's file name.
    pub fn set_key(&mut self, key: [u8; 32]) {
        self.key = key;
    }

    /// Byte offset of the package GUID in the plain summary.
    pub fn guid_offset(&self) -> usize {
        self.counts_pos + 11 * 4
    }

    pub fn set_guid(&mut self, guid: [u8; 16]) {
        let o = self.guid_offset();
        self.head[o..o + 16].copy_from_slice(&guid);
    }

    pub fn guid(&self) -> [u8; 16] {
        let o = self.guid_offset();
        self.head[o..o + 16].try_into().unwrap()
    }

    pub fn name(&self, idx: [i32; 2]) -> String {
        let base = self.names.get(idx[0].max(0) as usize).map(|n| n.text.as_str()).unwrap_or("None");
        if idx[1] > 0 { format!("{base}_{}", idx[1] - 1) } else { base.to_string() }
    }

    /// Index of `text` in the name table, adding it when missing.
    pub fn name_index(&mut self, text: &str) -> i32 {
        if let Some(i) = self.names.iter().position(|n| n.text.eq_ignore_ascii_case(text)) {
            return i as i32;
        }
        let mut raw = Vec::new();
        raw.extend_from_slice(&((text.len() + 1) as i32).to_le_bytes());
        raw.extend_from_slice(text.as_bytes());
        raw.push(0);
        raw.extend_from_slice(&[0, 0, 7, 0, 16, 0, 7, 0]);
        self.names.push(Name { text: text.to_string(), raw });
        (self.names.len() - 1) as i32
    }

    /// Object name for a package reference (>0 export, <0 import, 0 none).
    pub fn object_name(&self, r: i32) -> String {
        if r > 0 {
            self.exports.get(r as usize - 1).map(|e| self.name(e.name)).unwrap_or_default()
        } else if r < 0 {
            self.imports.get((-r) as usize - 1).map(|m| self.name(m.name)).unwrap_or_default()
        } else {
            "None".into()
        }
    }

    pub fn class_name(&self, r: i32) -> String {
        if r == 0 { "Class".into() } else { self.object_name(r) }
    }

    pub fn write(&self) -> io::Result<Vec<u8>> {
        let no = self.head.len();
        let names_buf: Vec<u8> = self.names.iter().flat_map(|n| n.raw.iter().copied()).collect();
        let mut imp_buf = Vec::with_capacity(self.imports.len() * 28);
        for m in &self.imports {
            for v in [m.class_package[0], m.class_package[1], m.class_name[0], m.class_name[1], m.outer, m.name[0], m.name[1]] {
                imp_buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        let io_ = no + names_buf.len();
        let eo = io_ + imp_buf.len();
        let exp_size: usize = self.exports.iter().map(|e| 72 + 4 * e.net_objects.len()).sum();
        let dep = eo + exp_size;

        let mut order: Vec<usize> = self.order.iter().copied().filter(|&i| i < self.exports.len() && !self.exports[i].data.is_empty()).collect();
        for i in 0..self.exports.len() {
            if !self.exports[i].data.is_empty() && !order.contains(&i) {
                order.push(i);
            }
        }
        let mut placed = vec![(0i32, 0i64); self.exports.len()];
        let mut body = Vec::new();
        body.extend_from_slice(&self.pre_data);
        let mut bounds = vec![dep, dep + self.pre_data.len()];
        for &i in &order {
            let e = &self.exports[i];
            let at = dep + body.len();
            placed[i] = (e.data.len() as i32, at as i64);
            bounds.push(at);
            body.extend_from_slice(&e.data);
            body.extend_from_slice(&e.gap);
        }
        let end = dep + body.len();

        let mut exp_buf = Vec::with_capacity(exp_size);
        for (i, e) in self.exports.iter().enumerate() {
            for v in [e.class, e.super_, e.outer, e.name[0], e.name[1], e.archetype] {
                exp_buf.extend_from_slice(&v.to_le_bytes());
            }
            exp_buf.extend_from_slice(&e.object_flags);
            exp_buf.extend_from_slice(&placed[i].0.to_le_bytes());
            exp_buf.extend_from_slice(&placed[i].1.to_le_bytes());
            exp_buf.extend_from_slice(&e.export_flags.to_le_bytes());
            exp_buf.extend_from_slice(&(e.net_objects.len() as i32).to_le_bytes());
            for v in &e.net_objects {
                exp_buf.extend_from_slice(&v.to_le_bytes());
            }
            exp_buf.extend_from_slice(&e.guid);
            exp_buf.extend_from_slice(&e.package_flags.to_le_bytes());
        }

        let mut cuts = vec![dep];
        for &b in &bounds {
            if b >= *cuts.last().unwrap() + CHUNK_TARGET {
                cuts.push(b);
            }
        }
        let mut chunks = Vec::new();
        for (k, &u) in cuts.iter().enumerate() {
            let next = cuts.get(k + 1).copied().unwrap_or(end);
            if next > u {
                chunks.push((u, next - u));
            }
        }
        let mut packed = Vec::with_capacity(chunks.len());
        for &(u, s) in &chunks {
            packed.push(compression::compress_chunk(&body[u - dep..u - dep + s])?);
        }

        let ccinfo = dep - no;
        let plain_len = ccinfo + 4 + chunks.len() * self.stride;
        let enc_len = (plain_len + 15) & !15;
        let mut garbage = self.garbage.clone();
        if garbage.len() < enc_len - plain_len {
            garbage.resize(enc_len - plain_len, 0);
        }
        let hsize = no + plain_len + garbage.len();
        let mut plain = vec![0u8; enc_len];
        plain[..names_buf.len()].copy_from_slice(&names_buf);
        plain[io_ - no..io_ - no + imp_buf.len()].copy_from_slice(&imp_buf);
        plain[eo - no..eo - no + exp_buf.len()].copy_from_slice(&exp_buf);
        put_i32(&mut plain, ccinfo, chunks.len() as i32);
        let mut co = hsize;
        for (k, &(u, s)) in chunks.iter().enumerate() {
            let st = ccinfo + 4 + k * self.stride;
            put_i64(&mut plain, st, u as i64);
            put_i32(&mut plain, st + 8, s as i32);
            put_i64(&mut plain, st + 12, co as i64);
            put_i32(&mut plain, st + 20, packed[k].len() as i32);
            co += packed[k].len();
        }

        let mut head = self.head.clone();
        put_i32(&mut head, 8, hsize as i32);
        let p = self.counts_pos;
        for (k, v) in [self.names.len(), no, self.exports.len(), eo, self.imports.len(), io_, dep, dep].into_iter().enumerate() {
            put_i32(&mut head, p + 4 * k, v as i32);
        }
        if self.gens > 0 {
            let last = self.gens_pos + 12 * (self.gens as usize - 1);
            put_i32(&mut head, last, self.exports.len() as i32);
            put_i32(&mut head, last + 4, self.names.len() as i32);
        }
        put_i32(&mut head, self.meta_pos, garbage.len() as i32);
        put_i32(&mut head, self.meta_pos + 4, ccinfo as i32);

        let enc = crypto::encrypt_ecb(&self.key, &plain);
        let mut out = Vec::with_capacity(co);
        out.extend_from_slice(&head);
        out.extend_from_slice(&enc);
        out.extend_from_slice(&garbage[enc_len - plain_len..]);
        for p in &packed {
            out.extend_from_slice(p);
        }
        if out.len() != co {
            return Err(bad("written package has the wrong size"));
        }
        Ok(out)
    }
}
