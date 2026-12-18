use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Component, Path};

use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use symcart_abi::{CartridgeError, MAX_CARTRIDGE_UNCOMPRESSED_BYTES};

const LOCAL_FILE_HEADER_SIG: u32 = 0x0403_4b50;
const CENTRAL_DIR_HEADER_SIG: u32 = 0x0201_4b50;
const END_OF_CENTRAL_DIR_SIG: u32 = 0x0605_4b50;

const METHOD_STORED: u16 = 0;
const METHOD_DEFLATED: u16 = 8;

const VERSION_NEEDED: u16 = 20;
const VERSION_MADE_BY_UNIX: u16 = (3 << 8) | 20;
const UTF8_FLAG: u16 = 0x0800;
const FIXED_DOS_TIME: u16 = 0x0000; // 00:00:00
const FIXED_DOS_DATE: u16 = 0x0021; // 1980-01-01
const UNIX_FILE_ATTRS: u32 = (0o100_644_u32) << 16;

/// Extracted entry from a `.symcart` ZIP archive prior to CRC/SHA-256 verification.
#[derive(Clone, Debug)]
pub(crate) struct ExtractedArchiveEntry {
    pub data: Vec<u8>,
    pub expected_crc32: u32,
}

/// Validates and normalizes an internal archive relative path (`/` separators, no traversal).
pub(crate) fn normalize_archive_path(raw: &str) -> Result<String, CartridgeError> {
    if raw.is_empty() || raw.contains('\\') || raw.contains('\0') || raw.contains(':') {
        return Err(CartridgeError::InvalidArchive(format!(
            "Unsafe or empty archive path '{raw}'"
        )));
    }
    if raw.starts_with('/') || raw.ends_with('/') {
        return Err(CartridgeError::InvalidArchive(format!(
            "Archive path '{raw}' must be a relative file path"
        )));
    }
    let mut parts = Vec::new();
    for seg in raw.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(CartridgeError::InvalidArchive(format!(
                "Invalid path segment '{seg}' in archive path '{raw}'"
            )));
        }
        parts.push(seg);
    }
    Ok(parts.join("/"))
}

/// Converts a filesystem path relative to `root` into a normalized archive path.
pub(crate) fn relative_archive_path(root: &Path, path: &Path) -> Result<String, CartridgeError> {
    let rel = path.strip_prefix(root).map_err(|e| {
        CartridgeError::InvalidArchive(format!(
            "Path '{}' is outside cartridge root '{}': {e}",
            path.display(),
            root.display()
        ))
    })?;
    let mut segments = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(s) => segments.push(s.to_string_lossy().into_owned()),
            _ => {
                return Err(CartridgeError::InvalidArchive(format!(
                    "Unsupported relative path component in '{}'",
                    rel.display()
                )));
            }
        }
    }
    normalize_archive_path(&segments.join("/"))
}

struct CentralDirRecord {
    name_bytes: Vec<u8>,
    method: u16,
    crc32: u32,
    compressed_size: u32,
    uncompressed_size: u32,
    local_header_offset: u32,
}

/// Packages sorted `entries` into a deterministic ZIP archive (`.symcart`) using normalized timestamps.
/// PNG files are stored uncompressed (since PNG IDAT chunks are already deflated), while manifests,
/// lockfiles, and WGSL shaders use deterministic level-6 DEFLATE when smaller than raw size.
pub(crate) fn write_deterministic_symcart_zip(
    entries: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, CartridgeError> {
    let mut total_uncompressed: u64 = 0;
    for (raw_path, data) in entries {
        normalize_archive_path(raw_path)?;
        total_uncompressed = total_uncompressed.saturating_add(data.len() as u64);
    }
    if total_uncompressed > MAX_CARTRIDGE_UNCOMPRESSED_BYTES {
        return Err(CartridgeError::ArchiveSizeExceeded {
            total_bytes: total_uncompressed,
            max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
        });
    }

    let mut out = Vec::new();
    let mut cd_records = Vec::with_capacity(entries.len());

    for (path, data) in entries {
        let norm_path = normalize_archive_path(path)?;
        let name_bytes = norm_path.into_bytes();
        let name_len = u16::try_from(name_bytes.len()).map_err(|_| {
            CartridgeError::InvalidArchive(format!("Archive path too long: '{path}'"))
        })?;
        let uncomp_len = u32::try_from(data.len()).map_err(|_| {
            CartridgeError::InvalidArchive(format!("Entry exceeds u32 size: '{path}'"))
        })?;
        let crc32 = crc32fast::hash(data);

        let (method, payload) = choose_entry_encoding(path, data)?;
        let comp_len = u32::try_from(payload.len()).map_err(|_| {
            CartridgeError::InvalidArchive(format!("Compressed entry exceeds u32 size: '{path}'"))
        })?;
        let local_offset = u32::try_from(out.len()).map_err(|_| {
            CartridgeError::InvalidArchive("Archive offset exceeded u32 limit".to_string())
        })?;

        // Local File Header (30 bytes + filename)
        out.extend_from_slice(&LOCAL_FILE_HEADER_SIG.to_le_bytes());
        out.extend_from_slice(&VERSION_NEEDED.to_le_bytes());
        out.extend_from_slice(&UTF8_FLAG.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&FIXED_DOS_TIME.to_le_bytes());
        out.extend_from_slice(&FIXED_DOS_DATE.to_le_bytes());
        out.extend_from_slice(&crc32.to_le_bytes());
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&uncomp_len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        out.extend_from_slice(&name_bytes);
        out.extend_from_slice(&payload);

        cd_records.push(CentralDirRecord {
            name_bytes,
            method,
            crc32,
            compressed_size: comp_len,
            uncompressed_size: uncomp_len,
            local_header_offset: local_offset,
        });
    }

    let cd_offset = u32::try_from(out.len()).map_err(|_| {
        CartridgeError::InvalidArchive("Central directory offset exceeded u32 limit".to_string())
    })?;

    for rec in &cd_records {
        let name_len = rec.name_bytes.len() as u16;
        out.extend_from_slice(&CENTRAL_DIR_HEADER_SIG.to_le_bytes());
        out.extend_from_slice(&VERSION_MADE_BY_UNIX.to_le_bytes());
        out.extend_from_slice(&VERSION_NEEDED.to_le_bytes());
        out.extend_from_slice(&UTF8_FLAG.to_le_bytes());
        out.extend_from_slice(&rec.method.to_le_bytes());
        out.extend_from_slice(&FIXED_DOS_TIME.to_le_bytes());
        out.extend_from_slice(&FIXED_DOS_DATE.to_le_bytes());
        out.extend_from_slice(&rec.crc32.to_le_bytes());
        out.extend_from_slice(&rec.compressed_size.to_le_bytes());
        out.extend_from_slice(&rec.uncompressed_size.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        out.extend_from_slice(&0_u16.to_le_bytes()); // comment len
        out.extend_from_slice(&0_u16.to_le_bytes()); // disk number start
        out.extend_from_slice(&0_u16.to_le_bytes()); // internal attrs
        out.extend_from_slice(&UNIX_FILE_ATTRS.to_le_bytes());
        out.extend_from_slice(&rec.local_header_offset.to_le_bytes());
        out.extend_from_slice(&rec.name_bytes);
    }

    let cd_size = u32::try_from(out.len() - (cd_offset as usize)).map_err(|_| {
        CartridgeError::InvalidArchive("Central directory size exceeded u32 limit".to_string())
    })?;
    let entry_count = u16::try_from(cd_records.len()).map_err(|_| {
        CartridgeError::InvalidArchive("Too many entries for standard ZIP archive".to_string())
    })?;

    // End of Central Directory (22 bytes)
    out.extend_from_slice(&END_OF_CENTRAL_DIR_SIG.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // disk num
    out.extend_from_slice(&0_u16.to_le_bytes()); // cd disk
    out.extend_from_slice(&entry_count.to_le_bytes());
    out.extend_from_slice(&entry_count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // comment len

    Ok(out)
}

fn choose_entry_encoding(path: &str, data: &[u8]) -> Result<(u16, Vec<u8>), CartridgeError> {
    if path.ends_with(".png") || data.len() < 32 {
        return Ok((METHOD_STORED, data.to_vec()));
    }
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
    encoder
        .write_all(data)
        .map_err(|e| CartridgeError::IoError(e.to_string()))?;
    let compressed = encoder
        .finish()
        .map_err(|e| CartridgeError::IoError(e.to_string()))?;
    if compressed.len() < data.len() {
        Ok((METHOD_DEFLATED, compressed))
    } else {
        Ok((METHOD_STORED, data.to_vec()))
    }
}

/// Reads a `.symcart` ZIP archive into memory while enforcing `MAX_CARTRIDGE_UNCOMPRESSED_BYTES`
/// before decompression (anti-zip-bomb guard) and returning raw bytes + header CRC-32 per path.
pub(crate) fn read_symcart_zip_raw(
    archive_bytes: &[u8],
) -> Result<(BTreeMap<String, ExtractedArchiveEntry>, u64), CartridgeError> {
    if archive_bytes.len() < 22 {
        return Err(CartridgeError::InvalidArchive(
            "Archive is shorter than minimum ZIP EOCD length".to_string(),
        ));
    }

    let eocd_pos = find_eocd(archive_bytes)?;
    let disk_no = read_u16(archive_bytes, eocd_pos + 4)?;
    let cd_disk = read_u16(archive_bytes, eocd_pos + 6)?;
    let disk_entries = read_u16(archive_bytes, eocd_pos + 8)?;
    let total_entries = read_u16(archive_bytes, eocd_pos + 10)?;
    let cd_size = read_u32(archive_bytes, eocd_pos + 12)? as usize;
    let cd_offset = read_u32(archive_bytes, eocd_pos + 16)? as usize;

    if disk_no != 0 || cd_disk != 0 || disk_entries != total_entries {
        return Err(CartridgeError::InvalidArchive(
            "Multi-disk .symcart archives are not supported".to_string(),
        ));
    }
    if cd_offset == u32::MAX as usize || cd_size == u32::MAX as usize || total_entries == u16::MAX {
        return Err(CartridgeError::InvalidArchive(
            "Zip64 extensions are not permitted for .symcart bundles".to_string(),
        ));
    }
    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| CartridgeError::InvalidArchive("Central directory overflow".to_string()))?;
    if cd_end > eocd_pos {
        return Err(CartridgeError::InvalidArchive(
            "Central directory exceeds archive bounds".to_string(),
        ));
    }

    let mut parsed_headers = Vec::with_capacity(total_entries as usize);
    let mut cursor = cd_offset;
    let mut declared_total_uncompressed: u64 = 0;

    for _ in 0..total_entries {
        if cursor + 46 > cd_end {
            return Err(CartridgeError::InvalidArchive(
                "Truncated central directory header".to_string(),
            ));
        }
        let sig = read_u32(archive_bytes, cursor)?;
        if sig != CENTRAL_DIR_HEADER_SIG {
            return Err(CartridgeError::InvalidArchive(
                "Invalid central directory header signature".to_string(),
            ));
        }
        let method = read_u16(archive_bytes, cursor + 10)?;
        let crc32 = read_u32(archive_bytes, cursor + 16)?;
        let compressed_size = read_u32(archive_bytes, cursor + 20)?;
        let uncompressed_size = read_u32(archive_bytes, cursor + 24)?;
        let name_len = read_u16(archive_bytes, cursor + 28)? as usize;
        let extra_len = read_u16(archive_bytes, cursor + 30)? as usize;
        let comment_len = read_u16(archive_bytes, cursor + 32)? as usize;
        let local_offset = read_u32(archive_bytes, cursor + 42)?;

        if compressed_size == u32::MAX || uncompressed_size == u32::MAX || local_offset == u32::MAX
        {
            return Err(CartridgeError::InvalidArchive(
                "Zip64 entry markers are not permitted".to_string(),
            ));
        }

        let name_start = cursor + 46;
        let next_cursor = name_start
            .checked_add(name_len)
            .and_then(|v| v.checked_add(extra_len))
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| {
                CartridgeError::InvalidArchive(
                    "Central directory entry length overflow".to_string(),
                )
            })?;
        if next_cursor > cd_end {
            return Err(CartridgeError::InvalidArchive(
                "Central directory entry extends past CD".to_string(),
            ));
        }

        let raw_name = std::str::from_utf8(&archive_bytes[name_start..name_start + name_len])
            .map_err(|_| {
                CartridgeError::InvalidArchive("Non-UTF8 path in .symcart archive".to_string())
            })?;
        let norm_name = normalize_archive_path(raw_name)?;

        declared_total_uncompressed =
            declared_total_uncompressed.saturating_add(uncompressed_size as u64);
        if declared_total_uncompressed > MAX_CARTRIDGE_UNCOMPRESSED_BYTES {
            return Err(CartridgeError::ArchiveSizeExceeded {
                total_bytes: declared_total_uncompressed,
                max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
            });
        }

        parsed_headers.push((
            norm_name,
            CentralDirRecord {
                name_bytes: Vec::new(),
                method,
                crc32,
                compressed_size,
                uncompressed_size,
                local_header_offset: local_offset,
            },
        ));
        cursor = next_cursor;
    }

    let mut entries = BTreeMap::new();
    let mut actual_total_uncompressed: u64 = 0;

    for (name, rec) in parsed_headers {
        let local_off = rec.local_header_offset as usize;
        if local_off + 30 > cd_offset {
            return Err(CartridgeError::InvalidArchive(format!(
                "Invalid local header offset for '{name}'"
            )));
        }
        if read_u32(archive_bytes, local_off)? != LOCAL_FILE_HEADER_SIG {
            return Err(CartridgeError::InvalidArchive(format!(
                "Bad local header signature for '{name}'"
            )));
        }
        let local_name_len = read_u16(archive_bytes, local_off + 26)? as usize;
        let local_extra_len = read_u16(archive_bytes, local_off + 28)? as usize;
        let data_start = local_off
            .checked_add(30)
            .and_then(|v| v.checked_add(local_name_len))
            .and_then(|v| v.checked_add(local_extra_len))
            .ok_or_else(|| {
                CartridgeError::InvalidArchive(format!("Local header overflow for '{name}'"))
            })?;
        let data_end = data_start
            .checked_add(rec.compressed_size as usize)
            .ok_or_else(|| {
                CartridgeError::InvalidArchive(format!("Entry data overflow for '{name}'"))
            })?;
        if data_end > cd_offset {
            return Err(CartridgeError::InvalidArchive(format!(
                "Compressed payload for '{name}' overlaps central directory"
            )));
        }

        let compressed_slice = &archive_bytes[data_start..data_end];
        let remaining_budget =
            MAX_CARTRIDGE_UNCOMPRESSED_BYTES.saturating_sub(actual_total_uncompressed);

        let data = match rec.method {
            METHOD_STORED => {
                if compressed_slice.len() != rec.uncompressed_size as usize {
                    return Err(CartridgeError::InvalidArchive(format!(
                        "Stored entry '{name}' size mismatch"
                    )));
                }
                if (compressed_slice.len() as u64) > remaining_budget {
                    return Err(CartridgeError::ArchiveSizeExceeded {
                        total_bytes: actual_total_uncompressed + compressed_slice.len() as u64,
                        max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
                    });
                }
                compressed_slice.to_vec()
            }
            METHOD_DEFLATED => {
                let mut decoder =
                    DeflateDecoder::new(compressed_slice).take(remaining_budget.saturating_add(1));
                let mut buf = Vec::with_capacity(
                    (rec.uncompressed_size as usize).min(remaining_budget as usize),
                );
                decoder.read_to_end(&mut buf).map_err(|e| {
                    CartridgeError::InvalidArchive(format!("DEFLATE error on '{name}': {e}"))
                })?;
                if (buf.len() as u64) > remaining_budget {
                    return Err(CartridgeError::ArchiveSizeExceeded {
                        total_bytes: actual_total_uncompressed + buf.len() as u64,
                        max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
                    });
                }
                if buf.len() != rec.uncompressed_size as usize {
                    return Err(CartridgeError::InvalidArchive(format!(
                        "Decompressed size mismatch for '{name}'"
                    )));
                }
                buf
            }
            other => {
                return Err(CartridgeError::InvalidArchive(format!(
                    "Unsupported ZIP compression method {other} for '{name}'"
                )));
            }
        };

        actual_total_uncompressed = actual_total_uncompressed.saturating_add(data.len() as u64);
        if entries
            .insert(
                name.clone(),
                ExtractedArchiveEntry {
                    data,
                    expected_crc32: rec.crc32,
                },
            )
            .is_some()
        {
            return Err(CartridgeError::InvalidArchive(format!(
                "Duplicate archive entry '{name}'"
            )));
        }
    }

    Ok((entries, actual_total_uncompressed))
}

fn find_eocd(bytes: &[u8]) -> Result<usize, CartridgeError> {
    let min_pos = bytes.len().saturating_sub(22 + 65_535);
    let mut idx = bytes.len() - 22;
    loop {
        if read_u32(bytes, idx)? == END_OF_CENTRAL_DIR_SIG {
            let comment_len = read_u16(bytes, idx + 20)? as usize;
            if idx + 22 + comment_len == bytes.len() {
                return Ok(idx);
            }
        }
        if idx == min_pos {
            break;
        }
        idx -= 1;
    }
    Err(CartridgeError::InvalidArchive(
        "Missing ZIP End-of-Central-Directory record in .symcart".to_string(),
    ))
}

#[inline]
fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, CartridgeError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| CartridgeError::InvalidArchive("Unexpected EOF reading u16".to_string()))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

#[inline]
fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, CartridgeError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| CartridgeError::InvalidArchive("Unexpected EOF reading u32".to_string()))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
