//! Kiln extraction contract using the repository's existing read-only KFC parser.
use super::{Error, ErrorCode, Result};
use ::kfc::{
    container::{KFCFile, KFCReader},
    guid::ContentHash as ParserHash,
};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
pub fn fnv1a32(data: &[u8]) -> u32 {
    ::kfc::hash::fnv_bytes(data)
}
/// `keen::ContentHash`: `{size, h0, h1, h2}`; the key of a content blob in the `.dat` containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentHash {
    pub size: u32,
    pub h: [u32; 3],
}

impl ContentHash {
    pub fn from_bytes(b: &[u8]) -> Option<ContentHash> {
        Some(ContentHash {
            size: u32_at(b, 0)?,
            h: [u32_at(b, 4)?, u32_at(b, 8)?, u32_at(b, 12)?],
        })
    }
    pub fn to_bytes(&self) -> [u8; 16] {
        let mut o = [0u8; 16];
        o[..4].copy_from_slice(&self.size.to_le_bytes());
        for i in 0..3 {
            o[4 + 4 * i..8 + 4 * i].copy_from_slice(&self.h[i].to_le_bytes());
        }
        o
    }
    pub fn is_null(&self) -> bool {
        self.size == 0 && self.h == [0; 3]
    }
}

/// A resource key: `{guid (keen::Guid memory order), type hash, part}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ResourceKey {
    pub guid: [u8; 16],
    pub type_hash: u32,
    pub part: u32,
}

impl ResourceKey {
    /// Canonical lower-case GUID text (Windows `{u32, u16, u16, u8[8]}` layout, like tools/kfc `guid_text`).
    pub fn guid_text(&self) -> String {
        guid_text(&self.guid)
    }
}

pub fn guid_text(g: &[u8; 16]) -> String {
    let d1 = u32::from_le_bytes([g[0], g[1], g[2], g[3]]);
    let d2 = u16::from_le_bytes([g[4], g[5]]);
    let d3 = u16::from_le_bytes([g[6], g[7]]);
    format!(
        "{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g[8], g[9], g[10], g[11], g[12], g[13], g[14], g[15]
    )
}

pub(crate) fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4)
        .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
}
pub(crate) fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]]))
}
pub(crate) fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    b.get(o..o + 8)
        .map(|x| u64::from_le_bytes(x.try_into().unwrap()))
}
pub(crate) fn i32_at(b: &[u8], o: usize) -> Option<i32> {
    u32_at(b, o).map(|v| v as i32)
}

#[derive(Clone, Copy)]
pub struct ContentLoc {
    pub container: u16,
    pub offset: u64,
}
#[derive(Clone, Copy)]
pub struct Bundle {
    pub layout: u32,
}
pub struct Kfc {
    pub path: PathBuf,
    pub version: String,
    reader: KFCReader,
    content_root: PathBuf,
    backup: bool,
}
fn error(value: impl std::fmt::Display) -> Error {
    Error::new(ErrorCode::Parse, value.to_string())
}
pub fn read_version(path: &Path) -> Result<String> {
    KFCFile::get_version_tag(path).map_err(error)
}
impl Kfc {
    pub fn open(path: &Path) -> Result<Self> {
        let dir = path
            .parent()
            .ok_or_else(|| Error::not_found("Game data folder"))?;
        let stem = path
            .file_stem()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::not_found("Game data name"))?;
        let reader = KFCReader::new(dir, stem).map_err(error)?;
        Ok(Self {
            path: path.into(),
            version: reader.file().game_version().into(),
            reader,
            content_root: dir.into(),
            backup: false,
        })
    }
    pub fn open_unpatched(path: &Path) -> Result<Self> {
        let root = path
            .parent()
            .ok_or_else(|| Error::not_found("Game directory"))?;
        let Some(originals) =
            shroudforge_game_files::originals::verified_originals_directory(root, "client")
                .map_err(error)?
        else {
            return Self::open(path);
        };
        let reader = KFCReader::new(&originals, "enshrouded").map_err(error)?;
        Ok(Self {
            path: originals.join("enshrouded.kfc"),
            version: reader.file().game_version().into(),
            reader,
            content_root: root.into(),
            backup: true,
        })
    }
    pub fn is_backup(&self) -> bool {
        self.backup
    }
    pub fn bundle(&self, hash: u32) -> Option<Bundle> {
        self.reader
            .file()
            .resource_bundles()
            .get(&hash)
            .map(|bundle| Bundle {
                layout: bundle.internal_hash,
            })
    }
    pub fn resources_of_type(&self, hash: u32) -> Vec<(usize, ResourceKey)> {
        self.reader
            .file()
            .resources()
            .keys()
            .iter()
            .enumerate()
            .filter(|(_, key)| key.type_hash() == hash)
            .map(|(index, key)| {
                (
                    index,
                    ResourceKey {
                        guid: *key.guid().data(),
                        type_hash: hash,
                        part: key.part_index(),
                    },
                )
            })
            .collect()
    }
    pub fn read(&self, index: usize) -> Result<Vec<u8>> {
        let id = self
            .reader
            .file()
            .resources()
            .keys()
            .get(index)
            .ok_or_else(|| Error::not_found("Game resource"))?;
        self.reader
            .new_cursor()
            .map_err(error)?
            .read_resource(id)
            .map_err(error)?
            .ok_or_else(|| Error::not_found("Game resource data"))
    }
    pub fn content_location(&self, hash: &ContentHash) -> Option<ContentLoc> {
        let entry = self
            .reader
            .file()
            .contents()
            .get(&ParserHash::from(hash.to_bytes()))?;
        Some(ContentLoc {
            container: entry.container_index as u16,
            offset: entry.offset,
        })
    }
    pub fn read_content_prefix(&self, hash: &ContentHash, len: Option<usize>) -> Result<Vec<u8>> {
        let location = self
            .content_location(hash)
            .ok_or_else(|| Error::not_found("Game content"))?;
        let path = self
            .content_root
            .join(format!("enshrouded_{:03}.dat", location.container));
        let mut input = std::fs::File::open(&path).map_err(error)?;
        let length = len.unwrap_or(hash.size as usize).min(hash.size as usize);
        if location
            .offset
            .checked_add(length as u64)
            .is_none_or(|end| {
                input
                    .metadata()
                    .map_or(true, |metadata| end > metadata.len())
            })
        {
            return Err(Error::new(ErrorCode::Parse, "Game content is truncated"));
        }
        input
            .seek(SeekFrom::Start(location.offset))
            .map_err(error)?;
        let mut bytes = vec![0; length];
        input.read_exact(&mut bytes).map_err(error)?;
        Ok(bytes)
    }
    pub fn read_content(&self, hash: &ContentHash) -> Result<Vec<u8>> {
        self.read_content_prefix(hash, None)
    }
}
