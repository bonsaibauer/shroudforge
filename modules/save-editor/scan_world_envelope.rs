// Adapted from Kiln (MIT). See CREDITS.md.
//! Read-only `.ksd` voxel-store envelope scanner and Kiln version guard.
//!
//! Enshrouded's vanilla Solid `VoxelStore` has a fixed `38 MiB` TLSF heap and
//! `32,768`-chunk table (`0.2.0-dev.33.10` expands both dynamically in Kiln).
//! Because the client/host builds L5..L0 mipmaps on top of the saved L6 chunks,
//! worlds past ~25,000 unique L6 chunks or ~26 MiB estimated L6 TLSF footprint
//! may cross vanilla's ceiling on load — causing hall-of-mirrors texture smearing
//! or silent block loss that becomes permanent on the next autosave.
//!
//! This module scans local `world*.ksd` SV2C saves strictly read-only, parses
//! `world_metadata` (for display name) and `base*` v6 voxel blobs (format
//! verified against `native/services/build/voxel_save.h` and `docs/re/build.md`),
//! deduplicates `(x, y, z)` chunks across overlapping bases, and computes the
//! calibrated L6 TLSF footprint from `FINDINGS.md` / `SMEAR-RE.md`.

use serde::{Deserialize, Serialize};
use shroudforge_loader_config::savegame_sets as sets;
use std::collections::HashMap;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Unique L6 chunk count at or above which a world exceeds vanilla's safe envelope
/// (catches both ~28,992-chunk mip-smear worlds and 32,768+ block-drop worlds while
/// staying silent on stock <= 16-altar worlds at ~16,700 chunks).
pub const VANILLA_CHUNK_THRESHOLD: u32 = 25_000;

/// Estimated L6 TLSF footprint (MiB) at or above which a world exceeds vanilla's safe
/// envelope (leaving headroom for L5..L0 mipmaps inside vanilla's 38 MiB heap).
pub const VANILLA_MIB_THRESHOLD: f64 = 26.0;

/// First Kiln version with dynamic Solid `VoxelStore` expansion.
pub const MIN_SAFE_KILN_VERSION: &str = "0.2.0-dev.33.10";

// Hard safety bounds so corrupt or adversarial files can never OOM or hang the launcher.
const MAX_KSD_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_DIR_ENTRIES: usize = 4_096;
const MAX_ENTRY_NAME_BYTES: usize = 256;
// Bound work across all slots, including overlapping bases and directories without any saves.
pub(super) const MAX_VISITED_ENTRIES: usize = 16_384;
const MAX_TOTAL_VOXEL_BYTES: usize = 256 * 1024 * 1024;
const MAX_WINDOW_LOG: u32 = 24; // 16 MiB of decoder history, independent of the claimed frame size
/// Enshrouded's base loader rejects voxel blobs larger than `0x00A0_0000` (10 MiB).
const MAX_VOXEL_BLOB_BYTES: usize = 0x00A0_0000;
const MAX_SCAN_DEPTH: usize = 8;
const MAX_SCANNED_FILES: usize = 64;
const VOXEL_V6_HEADER_BYTES: usize = 1 + 256 * 16; // version byte + 256 x 16B material GUIDs
                                                   // Even a uniform chunk needs an 8-byte key and 64 one-byte descriptors.
const MAX_CHUNKS_PER_BASE: usize = (MAX_VOXEL_BLOB_BYTES - VOXEL_V6_HEADER_BYTES) / (8 + 64);
const MAX_UNIQUE_CHUNKS: usize = 262_144;
const MAX_BRICK_PAYLOAD_LEN: usize = 2_048;

// Calibrated Solid VoxelStore TLSF constants (FINDINGS.md §1.1 / SMEAR-RE.md §2.1):
const TLSF_CONTROL_BYTES: u64 = 0x1988; // 6,536 B TLSF control_t
const TLSF_MIN_PAYLOAD_BYTES: u64 = 24; // minimum TLSF allocation payload
const TLSF_HEADER_BYTES: u64 = 8; // uncounted 8-byte TLSF block header per allocation
const HASHMAP_SMALL_BYTES: u64 = 1_056_768 + 24; // <= 32,768 chunks (65,536 buckets)
const HASHMAP_LARGE_BYTES: u64 = 4_227_072 + 24; // > 32,768 chunks (262,144 buckets)
const CHUNK_SLAB_CAPACITY: u64 = 1_024; // chunks per VoxelChunkSlab
const CHUNK_SLAB_BYTES: u64 = 327_688 + TLSF_HEADER_BYTES; // 327,688 B slab + 8 B header

/// Voxel envelope summary for a single scanned `world*.ksd` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldVoxelEnvelope {
    /// Display name from `world_metadata` when available and valid UTF-8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// File basename (e.g. `world0.ksd`).
    pub file: String,
    /// Full path on disk.
    pub path: String,
    /// Steam user ID when inside Steam `userdata/`, else `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_id: Option<String>,
    /// Number of valid `base*` records found in the save.
    pub base_count: u32,
    /// Number of unique level-6 chunk keys `(x, y, z)` across all bases.
    pub unique_l6_chunks: u32,
    /// Estimated in-memory TLSF footprint (MiB) of L6 chunks, brick tables, and mixed bricks.
    pub estimated_l6_mib: f64,
    /// `true` when `unique_l6_chunks >= VANILLA_CHUNK_THRESHOLD` or `estimated_l6_mib >= VANILLA_MIB_THRESHOLD`.
    pub exceeds_vanilla: bool,
}

/// Result of scanning local saves for worlds exceeding vanilla's building-memory envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoxelEnvelopeReport {
    /// Only worlds where `exceeds_vanilla == true`, sorted deterministically by file/path.
    pub worlds: Vec<WorldVoxelEnvelope>,
    /// A slot could not be checked completely. Never describe this as a clean scan.
    #[serde(default)]
    pub incomplete: bool,
    /// Local-only backup requirements for slots whose size could not be determined.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unchecked_worlds: Vec<String>,
    pub chunk_threshold: u32,
    pub mib_threshold: f64,
    pub min_safe_kiln_version: String,
}

impl Default for VoxelEnvelopeReport {
    fn default() -> Self {
        Self {
            worlds: Vec::new(),
            incomplete: false,
            unchecked_worlds: Vec::new(),
            chunk_threshold: VANILLA_CHUNK_THRESHOLD,
            mib_threshold: VANILLA_MIB_THRESHOLD,
            min_safe_kiln_version: MIN_SAFE_KILN_VERSION.to_string(),
        }
    }
}

/// Pure in-memory metrics parsed from a single SV2C `.ksd` byte buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedWorldEnvelope {
    pub incomplete: bool,
    pub display_name: Option<String>,
    pub base_count: u32,
    pub unique_l6_chunks: u32,
    pub estimated_l6_mib: f64,
    pub exceeds_vanilla: bool,
}

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let slice = buf.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

#[inline]
fn read_i16_le(buf: &[u8], off: usize) -> Option<i16> {
    let slice = buf.get(off..off.checked_add(2)?)?;
    Some(i16::from_le_bytes(slice.try_into().ok()?))
}

#[inline]
fn tlsf_alloc_bytes(payload: u64) -> u64 {
    let aligned = (payload + 7) & !7;
    aligned.max(TLSF_MIN_PAYLOAD_BYTES) + TLSF_HEADER_BYTES
}

/// A directory entry is a hard input boundary. Only read the fields of interest,
/// even if the raw or zstd body has a very large trailing entity list.
fn read_block<T>(
    mut input: impl Read,
    expected_kind: u8,
    parse: impl FnOnce(u32, &mut dyn Read) -> Option<T>,
) -> Option<T> {
    let mut header = [0u8; 14];
    input.read_exact(&mut header).ok()?;
    if &header[..4] != b"S2BH" || read_u32_le(&header, 4)? != 2 || header[8] != expected_kind {
        return None;
    }
    let version = read_u32_le(&header, 10)?;
    match header[9] {
        0 => parse(version, &mut input),
        1 => {
            let mut decoder = zstd::stream::read::Decoder::new(input).ok()?;
            decoder.window_log_max(MAX_WINDOW_LOG).ok()?;
            parse(version, &mut decoder)
        }
        _ => None,
    }
}

/// Extracts the world display name from a decompressed `world_metadata` S2BH block (`kind == 11`).
///
/// Binary layout verified on Enshrouded `client-26430625` (`inner_ver == 2`) and Hotfix 9
/// `client-27410447` (`inner_ver == 3`): 57-byte fixed header (`GUID[16] + 3*u64 + u8 + u32 + u64 + u32`)
/// followed by `u32_le name_len` and UTF-8 bytes.
fn parse_world_metadata_name(inner_ver: u32, payload: &mut dyn Read) -> Option<String> {
    if inner_ver < 2 {
        return None;
    }
    let mut header = [0u8; 61];
    payload.read_exact(&mut header).ok()?;
    let name_len = read_u32_le(&header, 57)? as usize;
    let mut buf = [0u8; 128];
    let name = buf.get_mut(..name_len)?;
    payload.read_exact(name).ok()?;
    let trimmed = std::str::from_utf8(name).ok()?.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(trimmed.to_string())
}

type Chunks = HashMap<(i16, i16, i16), [u16; 64]>;

fn parse_base(
    inner_ver: u32,
    body: &mut dyn Read,
    chunks: &mut Chunks,
    remaining: &mut usize,
) -> Option<()> {
    // BaseId[16], then 6*i32 bounds (v2) or 2*float4 bounds (v0/1).
    let offset = match inner_ver {
        2 => 40,
        0 | 1 => 48,
        _ => return None,
    };
    let mut header = [0u8; 52];
    body.read_exact(&mut header[..offset + 4]).ok()?;
    let len = read_u32_le(&header, offset)? as usize;
    if len == 0 {
        return Some(());
    }
    if !(VOXEL_V6_HEADER_BYTES..=MAX_VOXEL_BLOB_BYTES).contains(&len) {
        return None;
    }
    *remaining = remaining.checked_sub(len)?;
    let mut blob = Vec::with_capacity(len.min(64 * 1024));
    body.take(len as u64).read_to_end(&mut blob).ok()?;
    if blob.len() != len || blob[0] != 6 {
        return None;
    }

    // Commit only complete v6 records. A malformed last chunk must not add a
    // valid-looking prefix to the next base's totals or change its brick lengths.
    let mut pending = Vec::new();
    let mut pos = VOXEL_V6_HEADER_BYTES;
    while pos < blob.len() {
        if pending.len() >= MAX_CHUNKS_PER_BASE {
            return None;
        }
        let x = read_i16_le(&blob, pos)?;
        let y = read_i16_le(&blob, pos + 2)?;
        let z = read_i16_le(&blob, pos + 4)?;
        if read_i16_le(&blob, pos + 6)? != 6 || x % 32 != 0 || y % 32 != 0 || z % 32 != 0 {
            return None;
        }
        pos += 8;
        let mut bricks = [0u16; 64];
        for brick in &mut bricks {
            match *blob.get(pos)? {
                0..=0x80 => pos += 1, // absent or uniform
                tag @ 0xc0..=0xff => {
                    let payload = (usize::from(tag & 0x3f) << 8) | usize::from(*blob.get(pos + 1)?);
                    if !(3..=MAX_BRICK_PAYLOAD_LEN).contains(&payload)
                        || 2 + payload > blob.len() - pos
                    {
                        return None;
                    }
                    *brick = (payload - 2) as u16; // trailing XXH3 check is not stored in memory
                    pos += 2 + payload;
                }
                _ => return None,
            }
        }
        pending.push(((x, y, z), bricks));
    }
    for (key, bricks) in pending {
        if let Some(existing) = chunks.get_mut(&key) {
            for (dst, src) in existing.iter_mut().zip(bricks) {
                *dst = (*dst).max(src);
            }
        } else if chunks.len() < MAX_UNIQUE_CHUNKS {
            chunks.insert(key, bricks);
        } else {
            return None;
        }
    }
    Some(())
}

/// Computes the calibrated L6 Solid `VoxelStore` TLSF footprint in MiB from deduplicated L6 chunks.
///
/// Formula (calibrated against `FINDINGS.md` §1.1 & `SMEAR-RE.md` §2.1):
/// - TLSF `control_t` (`0x1988` B)
/// - Chunk HashMap (`1,056,768 + 24` B up to 32,768 chunks; quadruples above)
/// - `ceil(unique_l6_chunks / 1024)` chunk slabs (`327,688 + 8` B each)
/// - Per-chunk brick pointer table (`align8(next_pow2(mixed) * 16).max(24) + 8` B) for chunks with mixed bricks
/// - Per-mixed-brick TLSF block (`align8(mem_len).max(24) + 8` B)
fn estimate_l6_tlsf_mib(chunks: &Chunks) -> f64 {
    let unique = chunks.len() as u64;
    if unique == 0 {
        return 0.0;
    }
    let hashmap_bytes = if unique > 32_768 {
        HASHMAP_LARGE_BYTES
    } else {
        HASHMAP_SMALL_BYTES
    };
    let slab_count = unique.div_ceil(CHUNK_SLAB_CAPACITY);
    let mut total_bytes = TLSF_CONTROL_BYTES + hashmap_bytes + slab_count * CHUNK_SLAB_BYTES;

    for bricks in chunks.values() {
        let mut mixed_count = 0usize;
        for &mem_len in bricks {
            if mem_len > 0 {
                mixed_count += 1;
                total_bytes = total_bytes.saturating_add(tlsf_alloc_bytes(u64::from(mem_len)));
            }
        }
        if mixed_count > 0 {
            let table_payload = (mixed_count.next_power_of_two() as u64) * 16;
            total_bytes = total_bytes.saturating_add(tlsf_alloc_bytes(table_payload));
        }
    }

    (total_bytes as f64) / (1024.0 * 1024.0)
}

/// Scans an in-memory `.ksd` SV2C save buffer and computes its L6 voxel envelope.
///
/// Returns `None` if `data` is not a valid SV2C container. Corrupt or unrecognized individual
/// blocks are skipped gracefully with zero panics.
pub fn scan_bytes(data: &[u8]) -> Option<ParsedWorldEnvelope> {
    let mut remaining = MAX_TOTAL_VOXEL_BYTES;
    scan_reader(&mut Cursor::new(data), data.len() as u64, &mut remaining)
}

fn exceeds_vanilla_envelope(chunks: u32, mib: f64) -> bool {
    chunks >= VANILLA_CHUNK_THRESHOLD || mib >= VANILLA_MIB_THRESHOLD
}

fn scan_reader(
    input: &mut (impl Read + Seek),
    size: u64,
    remaining: &mut usize,
) -> Option<ParsedWorldEnvelope> {
    if !(48..=MAX_KSD_FILE_BYTES).contains(&size) {
        return None;
    }
    let mut header = [0u8; 48];
    input.read_exact(&mut header).ok()?;
    if &header[..4] != b"SV2C" {
        return None;
    }
    let dir_off = u64::from(read_u32_le(&header, 40)?) + 40;
    let count = read_u32_le(&header, 44)? as usize;
    if dir_off < 48 || count > MAX_DIR_ENTRIES || dir_off + count as u64 * 20 > size {
        return None;
    }
    input.seek(SeekFrom::Start(dir_off)).ok()?;
    let mut directory = vec![0; count * 20];
    input.read_exact(&mut directory).ok()?;
    let mut blocks = Vec::new();
    let mut incomplete = false;
    for (i, entry) in directory.chunks_exact(20).enumerate() {
        let name_off = dir_off + (i * 20) as u64 + u64::from(read_u32_le(entry, 0)?);
        let name_len = read_u32_le(entry, 4)? as usize;
        let off = u64::from(read_u32_le(entry, 8)?);
        let len = u64::from(read_u32_le(entry, 12)?);
        if !(1..=MAX_ENTRY_NAME_BYTES).contains(&name_len) || name_off + name_len as u64 > size {
            incomplete = true;
            continue;
        }
        let mut name = [0; MAX_ENTRY_NAME_BYTES];
        let name = &mut name[..name_len];
        input.seek(SeekFrom::Start(name_off)).ok()?;
        input.read_exact(name).ok()?;
        let metadata = name == b"world_metadata";
        if metadata || name.starts_with(b"base") {
            if off < 48
                || len < 14
                || off + len > size
                || (off < dir_off + directory.len() as u64 && off + len > dir_off)
            {
                incomplete |= !metadata;
                continue;
            }
            blocks.push((off, len, metadata));
        }
    }

    let mut display_name = None;
    let mut base_count = 0;
    let mut chunks = Chunks::new();
    // SV2C blocks are disjoint. Do not decode a frame repeatedly through directory aliases.
    blocks.sort_unstable();
    let mut end = 48;
    for (off, len, metadata) in blocks {
        if off < end {
            incomplete = true;
            continue;
        }
        end = off + len;
        input.seek(SeekFrom::Start(off)).ok()?;
        let block = (&mut *input).take(len);
        if metadata {
            if display_name.is_none() {
                display_name = read_block(block, 11, parse_world_metadata_name);
            }
        } else if read_block(block, 2, |v, body| {
            parse_base(v, body, &mut chunks, remaining)
        })
        .is_some()
        {
            base_count += 1;
        } else {
            incomplete = true;
        }
    }

    let unique_l6_chunks = chunks.len() as u32;
    let estimated_l6_mib = estimate_l6_tlsf_mib(&chunks);
    let exceeds_vanilla = exceeds_vanilla_envelope(unique_l6_chunks, estimated_l6_mib);

    Some(ParsedWorldEnvelope {
        incomplete,
        display_name,
        base_count,
        unique_l6_chunks,
        estimated_l6_mib,
        exceeds_vanilla,
    })
}

/// Reads and scans a single `.ksd` file on disk (strictly read-only, symlink-safe, bounded size).
pub fn scan_file(path: &Path, steam_id: Option<String>) -> Option<WorldVoxelEnvelope> {
    let mut remaining = MAX_TOTAL_VOXEL_BYTES;
    scan_slot(path, steam_id, &mut remaining).map(|(world, _)| world)
}

pub(super) fn plain_directory(dir: &Path) -> bool {
    // Steam itself may be reached through a symlink. Check the save tree from
    // userdata or Saved Games down, including account and application folders.
    let root = dir
        .ancestors()
        .find(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.eq_ignore_ascii_case("userdata") || n.eq_ignore_ascii_case("Saved Games")
            })
        })
        .unwrap_or(dir);
    let mut current = root.to_owned();
    let plain = |path: &Path| {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_link(path, &m))
    };
    plain(&current)
        && dir.strip_prefix(root).is_ok_and(|rest| {
            rest.iter().all(|part| {
                current.push(part);
                plain(&current)
            })
        })
}

fn scan_slot(
    path: &Path,
    steam_id: Option<String>,
    remaining: &mut usize,
) -> Option<(WorldVoxelEnvelope, bool)> {
    if !plain_directory(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    ) {
        return None;
    }
    let pre_md = std::fs::symlink_metadata(path).ok()?;
    if !pre_md.is_file() || is_link(path, &pre_md) {
        return None;
    }
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        // Keep FILE_FLAG_OPEN_REPARSE_POINT for plain files to block TOCTOU link swaps, while letting
        // verified safe storage/cloud reparse points (OneDrive, dedup, WOF) open and read normally.
        if pre_md.file_attributes() & 0x400 == 0 {
            open.custom_flags(
                windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT,
            );
        }
    }
    let mut file = open.open(path).ok()?;
    let md = file.metadata().ok()?;
    if !md.is_file() || is_link(path, &md) {
        return None;
    }
    let parsed = scan_reader(&mut file, md.len(), remaining)?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    Some((
        WorldVoxelEnvelope {
            display_name: parsed.display_name,
            file: file_name,
            path: path.display().to_string(),
            steam_id,
            base_count: parsed.base_count,
            unique_l6_chunks: parsed.unique_l6_chunks,
            estimated_l6_mib: parsed.estimated_l6_mib,
            exceeds_vanilla: parsed.exceeds_vanilla,
        },
        parsed.incomplete,
    ))
}

/// True for Enshrouded Save2 world slot filenames (`world<digits>.ksd`, matching `saves::archive::classify_save_file`).
pub(crate) fn is_world_ksd(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".ksd") else {
        return false;
    };
    let Some(digits) = stem.strip_prefix("world") else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Default)]
struct Walk {
    files: Vec<(PathBuf, Option<String>)>,
    unchecked_worlds: Vec<String>,
    visited: usize,
    incomplete: bool,
}

impl Walk {
    fn collect(
        &mut self,
        dir: &Path,
        source: &sets::Location,
        include_backups: bool,
        depth: usize,
    ) {
        if depth > MAX_SCAN_DEPTH || self.visited >= MAX_VISITED_ENTRIES {
            self.incomplete = true;
            return;
        }
        if !plain_directory(dir) {
            self.incomplete = true;
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            self.incomplete = true;
            return;
        };
        for entry in entries {
            if self.visited >= MAX_VISITED_ENTRIES {
                self.incomplete = true;
                return;
            }
            self.visited += 1;
            let Ok(entry) = entry else {
                self.incomplete = true;
                continue;
            };
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                self.incomplete |= source.key.starts_with("local");
                continue;
            };
            let world = is_world_ksd(name);
            if world && self.files.len() + self.unchecked_worlds.len() >= MAX_SCANNED_FILES {
                self.incomplete = true;
                return;
            }
            let Ok(md) = std::fs::symlink_metadata(&path) else {
                self.incomplete = true;
                if world {
                    self.unchecked_worlds.push(path.display().to_string());
                }
                continue;
            };
            // neither the game's rolling copies nor its old-format ones are a world it loads
            let copies =
                name.eq_ignore_ascii_case("backup") || name.eq_ignore_ascii_case("migrated");
            let recurse = source.key.starts_with("local") && (include_backups || !copies);
            if is_link(&path, &md) || (world && !md.is_file()) {
                self.incomplete |= world || recurse;
                if world {
                    self.unchecked_worlds.push(path.display().to_string());
                }
                continue;
            }
            if world {
                self.files.push((path, source.steam_id.clone()));
            } else if md.is_dir() && recurse {
                self.collect(&path, source, include_backups, depth + 1);
            }
        }
    }
}

/// Scans only active world slots unless explicitly asked to include rolling backups.
pub fn scan_dirs_with_options(
    dirs: &[sets::Location],
    include_backups: bool,
) -> VoxelEnvelopeReport {
    let mut walk = Walk::default();
    for source in dirs.iter().filter(|d| !d.key.starts_with("kiln-")) {
        walk.collect(&source.path, source, include_backups, 0);
    }
    let mut remaining = MAX_TOTAL_VOXEL_BYTES;
    let mut report = VoxelEnvelopeReport {
        incomplete: walk.incomplete,
        unchecked_worlds: walk.unchecked_worlds,
        ..Default::default()
    };
    for (path, id) in walk.files {
        if let Some((world, partial)) = scan_slot(&path, id, &mut remaining) {
            report.incomplete |= partial;
            if world.exceeds_vanilla {
                report.worlds.push(world);
            } else if partial {
                report.unchecked_worlds.push(world.path);
            }
        } else {
            report.incomplete = true;
            report.unchecked_worlds.push(path.display().to_string());
        }
    }
    report
        .worlds
        .sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.path.cmp(&b.path)));
    report
}

/// Scans local save directories (ignoring `backup/` and `migrated/` folders) and returns worlds exceeding vanilla limits.
pub fn scan_dirs(dirs: &[sets::Location]) -> VoxelEnvelopeReport {
    scan_dirs_with_options(dirs, false)
}

fn is_link(_path: &Path, meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}
