/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
use std::io::{self, Cursor, Read, Seek, SeekFrom};

pub const PACKAGE_FILE_TAG: u32 = 0x9E2A83C1;

#[derive(Debug, Clone)]
pub struct FileSummary {
    pub tag: u32,
    pub file_version: u16,
    pub licensee_version: u16,
    pub total_header_size: i32,
    pub folder_name: String,
    pub package_flags: u32,
    pub name_count: i32,
    pub name_offset: i32,
    pub export_count: i32,
    pub export_offset: i32,
    pub import_count: i32,
    pub import_offset: i32,
    pub depends_offset: i32,
    pub import_export_guids_offset: i32,
    pub import_guids_count: i32,
    pub export_guids_count: i32,
    pub guid: [u8; 16],
    pub engine_version: u32,
    pub cooker_version: u32,
    pub engine_version_offset: usize,
}

#[derive(Debug, Clone)]
pub struct CompressionMeta {
    pub garbage_size: i32,

    pub compressed_chunks_offset: i32,
    pub last_block_size: i32,

    pub meta_file_offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressedChunk {
    pub uncompressed_offset: i64,
    pub uncompressed_size: i32,
    pub compressed_offset: i64,
    pub compressed_size: i32,
}

pub const CHUNK_ENTRY_FIELDS: usize = 24;

const CHUNK_ENTRY_STRIDES: [usize; 3] = [24, 32, 36];

#[derive(Debug, Clone)]
pub struct NameEntry {
    pub name: String,
    pub flags: u64,
}

pub(crate) fn read_i32(c: &mut Cursor<&[u8]>) -> io::Result<i32> {
    let mut b = [0u8; 4];
    c.read_exact(&mut b)?;
    Ok(i32::from_le_bytes(b))
}

fn read_i64(c: &mut Cursor<&[u8]>) -> io::Result<i64> {
    let mut b = [0u8; 8];
    c.read_exact(&mut b)?;
    Ok(i64::from_le_bytes(b))
}

fn read_u16(c: &mut Cursor<&[u8]>) -> io::Result<u16> {
    let mut b = [0u8; 2];
    c.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}

fn read_u32(c: &mut Cursor<&[u8]>) -> io::Result<u32> {
    let mut b = [0u8; 4];
    c.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64(c: &mut Cursor<&[u8]>) -> io::Result<u64> {
    let mut b = [0u8; 8];
    c.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

pub fn read_fstring(c: &mut Cursor<&[u8]>) -> io::Result<String> {
    const MAX_FSTRING_CHARS: i32 = 1_048_576;
    let len = read_i32(c)?;
    if len == 0 {
        return Ok(String::new());
    }
    if len > MAX_FSTRING_CHARS || len < -MAX_FSTRING_CHARS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("FString length {len} exceeds {MAX_FSTRING_CHARS}"),
        ));
    }
    if len > 0 {
        let mut buf = vec![0u8; len as usize];
        c.read_exact(&mut buf)?;
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        Ok(String::from_utf8_lossy(&buf[..end]).into_owned())
    } else {
        let char_count = (-len) as usize;
        let mut buf = vec![0u8; char_count * 2];
        c.read_exact(&mut buf)?;
        let words: Vec<u16> = buf.chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let end = words.iter().position(|&w| w == 0).unwrap_or(words.len());
        Ok(String::from_utf16_lossy(&words[..end]).to_owned())
    }
}

pub fn parse_prefix(data: &[u8]) -> io::Result<(FileSummary, CompressionMeta)> {
    let mut c = Cursor::new(data);

    let tag = read_u32(&mut c)?;
    if tag != PACKAGE_FILE_TAG {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a valid UPK (bad tag)"));
    }
    let file_version = read_u16(&mut c)?;
    let licensee_version = read_u16(&mut c)?;
    let total_header_size = read_i32(&mut c)?;
    let folder_name = read_fstring(&mut c)?;
    let package_flags = read_u32(&mut c)?;
    let name_count = read_i32(&mut c)?;
    let name_offset = read_i32(&mut c)?;
    let export_count = read_i32(&mut c)?;
    let export_offset = read_i32(&mut c)?;
    let import_count = read_i32(&mut c)?;
    let import_offset = read_i32(&mut c)?;
    let depends_offset = read_i32(&mut c)?;
    let import_export_guids_offset = read_i32(&mut c)?;
    let import_guids_count = read_i32(&mut c)?;
    let export_guids_count = read_i32(&mut c)?;
    let _thumbnail_table_offset = read_i32(&mut c)?;

    let mut guid = [0u8; 16];
    c.read_exact(&mut guid)?;

    let gen_count = read_i32(&mut c)?;
    if !(0..=16_384).contains(&gen_count) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("implausible generations count {gen_count}"),
        ));
    }
    for _ in 0..gen_count {
        let _ = read_i32(&mut c)?;
        let _ = read_i32(&mut c)?;
        let _ = read_i32(&mut c)?;
    }

    let engine_version_offset = c.position() as usize;
    let engine_version = read_u32(&mut c)?;
    let cooker_version = read_u32(&mut c)?;

    let _compression_flags = read_u32(&mut c)?;

    let std_chunk_count = read_i32(&mut c)?;
    if !(0..=16_384).contains(&std_chunk_count) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("implausible standard chunk count {std_chunk_count}"),
        ));
    }

    for _ in 0..std_chunk_count {
        let _ = read_i64(&mut c)?;
        let _ = read_i32(&mut c)?;
        let _ = read_i64(&mut c)?;
        let _ = read_i32(&mut c)?;
    }

    let _ = read_u32(&mut c)?;

    let additional_count = read_i32(&mut c)?;
    if !(0..=16_384).contains(&additional_count) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("implausible AdditionalPackagesToCook count {additional_count}"),
        ));
    }
    for _ in 0..additional_count {
        let _ = read_fstring(&mut c)?;
    }

    let tex_alloc_count = read_i32(&mut c)?;
    if !(0..=16_384).contains(&tex_alloc_count) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("implausible TextureAllocations count {tex_alloc_count}"),
        ));
    }
    for _ in 0..tex_alloc_count {

        for _ in 0..5 { let _ = read_i32(&mut c)?; }
        let inner = read_i32(&mut c)?;
        for _ in 0..inner { let _ = read_i32(&mut c)?; }
    }

    let meta_file_offset = c.position() as usize;
    let garbage_size = read_i32(&mut c)?;
    let compressed_chunks_offset = read_i32(&mut c)?;
    let last_block_size = read_i32(&mut c)?;

    let summary = FileSummary {
        tag,
        file_version,
        licensee_version,
        total_header_size,
        folder_name,
        package_flags,
        name_count,
        name_offset,
        export_count,
        export_offset,
        import_count,
        import_offset,
        depends_offset,
        import_export_guids_offset,
        import_guids_count,
        export_guids_count,
        guid,
        engine_version,
        cooker_version,
        engine_version_offset,
    };
    let meta = CompressionMeta {
        garbage_size,
        compressed_chunks_offset,
        last_block_size,
        meta_file_offset,
    };
    Ok((summary, meta))
}

pub fn parse_chunks(decrypted_block: &[u8], chunks_offset: i32) -> io::Result<Vec<CompressedChunk>> {
    parse_chunks_with_stride(decrypted_block, chunks_offset).map(|(_, chunks)| chunks)
}

pub fn parse_chunks_with_stride(
    decrypted_block: &[u8],
    chunks_offset: i32,
) -> io::Result<(usize, Vec<CompressedChunk>)> {
    if chunks_offset < 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "negative chunk table offset"));
    }
    let table_off = chunks_offset as usize;
    if table_off + 4 > decrypted_block.len() {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "chunk table offset past end of decrypted block"));
    }
    let count_raw: [u8; 4] = decrypted_block[table_off..table_off + 4]
        .try_into()
        .map_err(|_| io::Error::new(io::ErrorKind::UnexpectedEof, "truncated chunk count"))?;
    let count = i32::from_le_bytes(count_raw);
    if count < 1 || count > 65_536 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("implausible chunk count {count}"),
        ));
    }
    let count = count as usize;

    let mut last_err = String::new();
    for stride in CHUNK_ENTRY_STRIDES {
        match decode_chunk_table(decrypted_block, table_off, count, stride) {
            Ok(chunks) if chunk_table_plausible(&chunks) => return Ok((stride, chunks)),
            Ok(_) => {
                last_err = format!("stride {stride}: decoded {count} entries but values are not plausible");
            }
            Err(e) => last_err = format!("stride {stride}: {e}"),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!("no valid chunk-table stride among {:?} ({last_err})", CHUNK_ENTRY_STRIDES),
    ))
}

fn decode_chunk_table(
    plain: &[u8],
    table_off: usize,
    count: usize,
    stride: usize,
) -> io::Result<Vec<CompressedChunk>> {
    let need = table_off
        .checked_add(4)
        .and_then(|o| o.checked_add(count.checked_mul(stride).unwrap_or(usize::MAX)))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "chunk table size overflow"))?;
    if need > plain.len() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!("stride {stride} table needs {need} bytes, block is {}", plain.len()),
        ));
    }
    let mut chunks = Vec::with_capacity(count);
    for i in 0..count {
        let p = table_off + 4 + i * stride;
        chunks.push(read_chunk_fields(&plain[p..p + CHUNK_ENTRY_FIELDS]).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "truncated chunk entry")
        })?);
    }
    Ok(chunks)
}

fn read_chunk_fields(entry: &[u8]) -> Option<CompressedChunk> {
    if entry.len() < CHUNK_ENTRY_FIELDS {
        return None;
    }
    Some(CompressedChunk {
        uncompressed_offset: i64::from_le_bytes(entry.get(0..8)?.try_into().ok()?),
        uncompressed_size: i32::from_le_bytes(entry.get(8..12)?.try_into().ok()?),
        compressed_offset: i64::from_le_bytes(entry.get(12..20)?.try_into().ok()?),
        compressed_size: i32::from_le_bytes(entry.get(20..24)?.try_into().ok()?),
    })
}

fn chunk_table_plausible(chunks: &[CompressedChunk]) -> bool {
    if chunks.is_empty() {
        return false;
    }
    for c in chunks {
        if c.uncompressed_offset < 0 || c.compressed_offset < 0 {
            return false;
        }
        if c.uncompressed_size <= 0 || c.compressed_size <= 0 {
            return false;
        }

        if (c.compressed_size as i64) > (c.uncompressed_size as i64) + 4096 {
            return false;
        }
    }
    chunks.windows(2).all(|w| {
        w[1].uncompressed_offset > w[0].uncompressed_offset
            && w[1].uncompressed_offset - w[0].uncompressed_offset == w[0].uncompressed_size as i64
    })
}

pub fn parse_name_table(data: &[u8], name_offset: i32, name_count: i32) -> io::Result<Vec<NameEntry>> {
    let mut c = Cursor::new(data);
    c.seek(SeekFrom::Start(name_offset as u64))?;
    let mut names = Vec::with_capacity(name_count.max(0) as usize);
    for _ in 0..name_count.max(0) {
        let name = read_fstring(&mut c)?;
        let flags = read_u64(&mut c)?;
        names.push(NameEntry { name, flags });
    }
    Ok(names)
}

pub struct SummaryOffsets {
    pub total_header_size_offset: usize,
    pub name_count_offset: usize,
    pub name_offset_offset: usize,
    pub export_count_offset: usize,
    pub export_offset_offset: usize,
    pub import_count_offset: usize,
    pub import_offset_offset: usize,
    pub depends_offset_offset: usize,
    pub import_export_guids_offset_offset: usize,
}

pub fn find_summary_offsets(data: &[u8]) -> io::Result<SummaryOffsets> {
    let mut c = Cursor::new(data);
    let mut b4 = [0u8; 4];
    let mut b2 = [0u8; 2];

    c.read_exact(&mut b4)?;
    if u32::from_le_bytes(b4) != PACKAGE_FILE_TAG {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bad tag"));
    }
    c.read_exact(&mut b2)?;
    c.read_exact(&mut b2)?;

    let total_header_size_offset = c.position() as usize;
    c.read_exact(&mut b4)?;

    c.read_exact(&mut b4)?;
    let fstr_len = i32::from_le_bytes(b4);
    if fstr_len > 0 {
        c.seek(SeekFrom::Current(fstr_len as i64))?;
    } else if fstr_len < 0 {
        c.seek(SeekFrom::Current((-fstr_len * 2) as i64))?;
    }

    c.read_exact(&mut b4)?;
    let name_count_offset = c.position() as usize;
    c.read_exact(&mut b4)?;
    let name_offset_offset = c.position() as usize;
    c.read_exact(&mut b4)?;
    let export_count_offset = c.position() as usize;
    c.read_exact(&mut b4)?;
    let export_offset_offset = c.position() as usize;
    c.read_exact(&mut b4)?;
    let import_count_offset = c.position() as usize;
    c.read_exact(&mut b4)?;
    let import_offset_offset = c.position() as usize;
    c.read_exact(&mut b4)?;
    let depends_offset_offset = c.position() as usize;
    c.read_exact(&mut b4)?;
    let import_export_guids_offset_offset = c.position() as usize;

    Ok(SummaryOffsets {
        total_header_size_offset,
        name_count_offset,
        name_offset_offset,
        export_count_offset,
        export_offset_offset,
        import_count_offset,
        import_offset_offset,
        depends_offset_offset,
        import_export_guids_offset_offset,
    })
}

#[cfg(test)]
#[path = "../../local_tests/upk/parser/tests.rs"]
mod tests;
