//! The character creator's own pictures and voices, for the launcher's character look editor
//! (`launcher/src/editor/kiln/Appearance.jsx`): what the game's creator shows on its tiles, from the client's UI bundle
//! (`FbUiBundle.characterCustomizationOptions`, a `keen::CharacterCustomizationResource`; docs/re/character-editor-creator.md
//! section 3):
//!
//! | file | made from |
//! |---|---|
//! | `looks/preset/<id>.webp` | each creator preset's `previewImage` (`Male_01` .. `Female_13`, 256x368 in client 27410447), at its own size |
//! | `looks/hair/<id>.webp`, `looks/beard/<id>.webp` | each hairstyle's and beard's `previewImage` (679x686 and 560x560), fitted into [`STYLE_SIZE`] |
//! | `looks/voice/<id>.wav` | each voice pack's first `Customization` sound (the clip the creator plays), 16-bit PCM |
//!
//! `<id>` is the game's id of the choice in 8 lower-case hex digits, the same ids the editor's look table
//! (`launcher/src/editor/data/character-looks.json`) has: a preset's id, a hairstyle's or beard's item id (FNV-1a-32 of the
//! GUID; the beard "None" is `00000000`), a voice pack's id. Needs the game exe's reflection (field offsets by name; the
//! four resource types' layout hashes must equal the `.kfc`'s); without it there are no `looks/` and the editor draws its
//! own tiles. Sounds are FramelessQOA (decoded here, the codec of `tools/kfc/kfc/sound.py`, docs/re/audio.md) or
//! uncompressed PCM.

use super::kfc::{ContentHash, Kfc, fnv1a32, guid_text, i32_at, u16_at, u32_at};
use super::refl::{K_BLOB_ARRAY, TypeDb};
use super::res::UiTexture;
use crate::art::{Error, ErrorCode, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const DIR: &str = "looks";
/// The client's UI bundle (`keen::FbUiBundle`), the same GUID in every measured build (tools/kfc characterlooks.py).
pub const UI_BUNDLE: &str = "46e14df6-fb8f-4f66-9463-e23b9e19e48e";
/// Hairstyle and beard pictures are fitted into this square (the editor's tiles are about 96 CSS px).
pub const STYLE_SIZE: u32 = 192;
/// Preset pictures keep their size up to this (the game's are 256x368).
pub const PRESET_MAX: (u32, u32) = (256, 368);

const BUNDLE: &str = "keen::FbUiBundle";
const VOICE_PACK: &str = "keen::VoicePackResource";
const CONTAINER: &str = "keen::SoundContainerResource";
const SOUND: &str = "keen::SoundResource";
const SOUND_ENTRY: &str = "keen::SoundContainerResourceSoundEntry";

/// One list of the creator: where it is in the bundle and the fields of its element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct List {
    /// The `BlobArray` from the start of the bundle.
    pub off: usize,
    pub stride: usize,
    /// The element's 16-byte reference whose FNV-1a is the choice's id (`presetObject`, `itemReference`, `voice`).
    pub id: usize,
    /// `previewImage.image` (a `UiTextureResource` GUID); None for voices.
    pub image: Option<usize>,
}

/// Field offsets of the creator lists in the UI bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lay {
    pub presets: List,
    pub hair: List,
    pub beard: List,
    pub voices: List,
}

/// The creator's choices: (the game's id, a 16-byte reference: the picture's texture GUID, or the voice pack's GUID).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub presets: Vec<(u32, [u8; 16])>,
    pub hair: Vec<(u32, [u8; 16])>,
    pub beard: Vec<(u32, [u8; 16])>,
    pub voices: Vec<(u32, [u8; 16])>,
}

fn unsupported(what: impl Into<String>) -> Error {
    Error::new(
        ErrorCode::Unsupported,
        format!("The creator's pictures: {}", what.into()),
    )
}

/// Exe and data must describe the same layout of `name`.
fn same_layout(t: &TypeDb, kfc: &Kfc, name: &str) -> Result<()> {
    let exe = t.get(name).map(|r| r.layout);
    let data = kfc.bundle(fnv1a32(name.as_bytes())).map(|b| b.layout);
    if data.is_none() {
        return Err(unsupported(format!("no {name} in the data")));
    }
    if exe != data {
        return Err(Error::new(
            ErrorCode::Conflict,
            "The game's exe and data files are from different builds.",
        )
        .with_detail(serde_json::json!({"type": name, "exeLayout": exe, "kfcLayout": data})));
    }
    Ok(())
}

fn off(t: &TypeDb, ty: &str, path: &str) -> Result<usize> {
    t.path(ty, path)
        .map(|(o, _)| o as usize)
        .ok_or_else(|| unsupported(format!("{ty}.{path}")))
}

/// A `BlobArray` field of the bundle and its element type: (offset, element size, element type name).
fn array(t: &TypeDb, path: &str) -> Result<(usize, usize, String)> {
    let (o, ty) = t
        .path(BUNDLE, path)
        .ok_or_else(|| unsupported(format!("{BUNDLE}.{path}")))?;
    let arr = t.resolve(ty.ok_or_else(|| unsupported(path.to_string()))?);
    if arr.kind != K_BLOB_ARRAY {
        return Err(unsupported(format!("{path} is not a list")));
    }
    let el = arr
        .inner
        .as_deref()
        .and_then(|n| t.get(n))
        .map(|r| t.resolve(r))
        .ok_or_else(|| unsupported(format!("{path} element")))?;
    if el.size == 0 {
        return Err(unsupported(format!("{path} element size")));
    }
    Ok((o as usize, el.size as usize, el.name.clone()))
}

/// The bundle's creator lists, by field name.
pub fn layout(t: &TypeDb, kfc: &Kfc) -> Result<Lay> {
    same_layout(t, kfc, BUNDLE)?;
    let list = |field: &str, id: &str, image: bool| -> Result<List> {
        let (o, stride, el) = array(t, &format!("characterCustomizationOptions.{field}"))?;
        let id = off(t, &el, id)?;
        let image = if image {
            Some(off(t, &el, "previewImage.image")?)
        } else {
            None
        };
        if id + 16 > stride || image.is_some_and(|i| i + 16 > stride) {
            return Err(unsupported(format!("{field} element layout")));
        }
        Ok(List {
            off: o,
            stride,
            id,
            image,
        })
    };
    Ok(Lay {
        presets: list("presets", "presetObject", true)?,
        hair: list("hairItems", "itemReference", true)?,
        beard: list("beardItems", "itemReference", true)?,
        voices: list("voices", "voice", false)?,
    })
}

/// `{i32 rel, u32 count}` at `o` -> (absolute start, count), checked against the buffer for `stride`-byte elements.
fn blob_array(b: &[u8], o: usize, stride: usize) -> Option<(usize, usize)> {
    let rel = i32_at(b, o)? as i64;
    let n = u32_at(b, o + 4)? as usize;
    if n == 0 {
        return Some((0, 0));
    }
    let base = usize::try_from(o as i64 + rel).ok()?;
    (base.checked_add(n.checked_mul(stride)?)? <= b.len()).then_some((base, n))
}

fn ref16(b: &[u8], o: usize) -> Option<[u8; 16]> {
    b.get(o..o + 16)?.try_into().ok()
}

/// FNV-1a-32 of a 16-byte reference; 0 for the null GUID (the beard "None").
pub fn id_of(g: &[u8; 16]) -> u32 {
    if g.iter().all(|&b| b == 0) {
        0
    } else {
        fnv1a32(g)
    }
}

/// The creator's lists from the bundle's bytes; None when a list runs outside them.
pub fn options(bundle: &[u8], l: &Lay) -> Option<Options> {
    let read = |list: &List| -> Option<Vec<(u32, [u8; 16])>> {
        let (base, n) = blob_array(bundle, list.off, list.stride)?;
        (0..n)
            .map(|i| {
                let e = base + i * list.stride;
                let id = id_of(&ref16(bundle, e + list.id)?);
                let r = match list.image {
                    Some(im) => ref16(bundle, e + im)?,
                    None => ref16(bundle, e + list.id)?,
                };
                Some((id, r))
            })
            .collect()
    };
    Some(Options {
        presets: read(&l.presets)?,
        hair: read(&l.hair)?,
        beard: read(&l.beard)?,
        voices: read(&l.voices)?,
    })
}

// ---------------------------------------------------------------- sounds

/// A voice sample to write: a `keen::SoundResource`'s format and where its data is.
#[derive(Debug, Clone)]
pub struct Sound {
    pub name: String,
    pub channels: usize,
    pub rate: u32,
    pub frames: usize,
    /// FramelessQOA (else uncompressed little-endian 16-bit PCM).
    pub qoa: bool,
    /// The inline `data`, else the `streamedData` content blob.
    pub inline: Vec<u8>,
    pub streamed: Option<ContentHash>,
}

struct SoundLay {
    vp_sound: usize,
    vp_count: usize,
    customization: usize,
    entries: usize,
    var_size: usize,
    entry_type: u32,
    entry_sound: usize,
    ch: usize,
    fmt: usize,
    fps: usize,
    frames: usize,
    data: usize,
    streamed: usize,
    formats: HashMap<u64, String>,
    channel_names: HashMap<u64, String>,
}

/// Channels of a `keen::SoundChannelConfiguration` name.
fn channel_count(name: &str) -> Option<usize> {
    Some(match name {
        "Mono" => 1,
        "Stereo" => 2,
        "Quadrophonic" => 4,
        "FiveDotOne" => 6,
        "SevenDotOne" => 8,
        _ => return None,
    })
}

fn sound_layout(t: &TypeDb, kfc: &Kfc) -> Result<SoundLay> {
    for n in [VOICE_PACK, CONTAINER, SOUND] {
        same_layout(t, kfc, n)?;
    }
    let (vp_sound, arr) = t
        .path(VOICE_PACK, "sound")
        .ok_or_else(|| unsupported("VoicePackResource.sound"))?;
    let arr = t.resolve(arr.ok_or_else(|| unsupported("VoicePackResource.sound"))?);
    // keen::CharacterUtterance: Invalid 0, then the 18 utterances the array holds (Customization 11 is index 10)
    let utter = t
        .enum_values("keen::CharacterUtterance")
        .ok_or_else(|| unsupported("keen::CharacterUtterance"))?;
    let value = |n: &str| utter.iter().find(|(k, _)| k == n).map(|(_, v)| *v);
    let (Some(0), Some(c)) = (value("Invalid"), value("Customization")) else {
        return Err(unsupported("CharacterUtterance.Customization"));
    };
    let vp_count = arr.count as usize;
    if c == 0 || c as usize > vp_count || arr.size as usize != vp_count * 16 {
        return Err(unsupported("VoicePackResource.sound layout"));
    }
    let size = |ty: &str| {
        t.get(ty)
            .map(|r| r.size as usize)
            .filter(|&s| s > 0)
            .ok_or_else(|| unsupported(format!("{ty} size")))
    };
    let enum_map = |n: &str| -> Result<HashMap<u64, String>> {
        Ok(t.enum_values(n)
            .ok_or_else(|| unsupported(n.to_string()))?
            .into_iter()
            .map(|(k, v)| (v, k))
            .collect())
    };
    Ok(SoundLay {
        vp_sound: vp_sound as usize,
        vp_count,
        customization: c as usize - 1,
        entries: off(t, CONTAINER, "entries")?,
        var_size: size("keen::BlobVariant<keen::SoundContainerResourceEntry>")?,
        entry_type: fnv1a32(SOUND_ENTRY.as_bytes()),
        entry_sound: off(t, SOUND_ENTRY, "sound")?,
        ch: off(t, SOUND, "channelConfiguration")?,
        fmt: off(t, SOUND, "format")?,
        fps: off(t, SOUND, "framesPerSecond")?,
        frames: off(t, SOUND, "frameCount")?,
        data: off(t, SOUND, "data")?,
        streamed: off(t, SOUND, "streamedData.hash")?,
        formats: enum_map("keen::SoundDataFormat")?,
        channel_names: enum_map("keen::SoundChannelConfiguration")?,
    })
}

/// guid text -> resource index, for one type.
fn index_of(kfc: &Kfc, ty: &str) -> HashMap<String, usize> {
    kfc.resources_of_type(fnv1a32(ty.as_bytes()))
        .into_iter()
        .filter(|(_, k)| k.part == 0)
        .map(|(ix, k)| (k.guid_text(), ix))
        .collect()
}

/// The first sound of each voice pack's `Customization` container.
fn voice_sounds(kfc: &Kfc, t: &TypeDb, voices: &[(u32, [u8; 16])]) -> Result<Vec<(u32, Sound)>> {
    let l = sound_layout(t, kfc)?;
    let (packs, containers, sounds) = (
        index_of(kfc, VOICE_PACK),
        index_of(kfc, CONTAINER),
        index_of(kfc, SOUND),
    );
    let mut out = Vec::new();
    for (id, pack) in voices {
        let Some(&ix) = packs.get(&guid_text(pack)) else {
            continue;
        };
        let b = kfc.read(ix)?;
        if l.customization >= l.vp_count {
            continue;
        }
        let Some(cg) = ref16(&b, l.vp_sound + 16 * l.customization) else {
            continue;
        };
        let Some(&cix) = containers.get(&guid_text(&cg)) else {
            continue;
        };
        let cb = kfc.read(cix)?;
        let Some((base, n)) = blob_array(&cb, l.entries, l.var_size) else {
            continue;
        };
        // the first sound entry (the creator picks one at random; any of them is the voice)
        let first = (0..n).find_map(|i| {
            let o = base + i * l.var_size;
            if u32_at(&cb, o)? != l.entry_type {
                return None;
            }
            let at = usize::try_from(o as i64 + 4 + i32_at(&cb, o + 4)? as i64).ok()?;
            ref16(&cb, at + l.entry_sound)
        });
        let Some(sg) = first else { continue };
        let Some(&six) = sounds.get(&guid_text(&sg)) else {
            continue;
        };
        let sb = kfc.read(six)?;
        let bad = || {
            Error::new(
                ErrorCode::Parse,
                format!("SoundResource {}: {} bytes", guid_text(&sg), sb.len()),
            )
        };
        let ch_name = l
            .channel_names
            .get(&(*sb.get(l.ch).ok_or_else(bad)? as u64))
            .cloned()
            .unwrap_or_default();
        let fmt = l
            .formats
            .get(&(*sb.get(l.fmt).ok_or_else(bad)? as u64))
            .cloned()
            .unwrap_or_default();
        let (Some(channels), true) = (
            channel_count(&ch_name),
            fmt == "FramelessQOA" || fmt == "Uncompressed",
        ) else {
            continue;
        };
        let rate = u16_at(&sb, l.fps).ok_or_else(bad)? as u32;
        let frames = u32_at(&sb, l.frames).ok_or_else(bad)? as usize;
        let inline = match blob_array(&sb, l.data, 1) {
            Some((s, n)) if n > 0 => sb[s..s + n].to_vec(),
            _ => Vec::new(),
        };
        let streamed =
            ContentHash::from_bytes(sb.get(l.streamed..).ok_or_else(bad)?).filter(|h| !h.is_null());
        if rate == 0 || frames == 0 || (inline.is_empty() && streamed.is_none()) {
            continue;
        }
        out.push((
            *id,
            Sound {
                name: format!("voice {id:08x}"),
                channels,
                rate,
                frames,
                qoa: fmt == "FramelessQOA",
                inline,
                streamed,
            },
        ));
    }
    Ok(out)
}

/// The scale factors of FramelessQOA (QOA's `(s + 1) ^ 2.75`, rounded as the exe's table).
const SCALEFACTORS: [i32; 16] = [
    1, 7, 21, 45, 84, 138, 211, 304, 421, 562, 731, 928, 1157, 1419, 1715, 2048,
];
const DQ_BASE: [f64; 8] = [0.75, -0.75, 2.5, -2.5, 4.5, -4.5, 7.0, -7.0];
const SLICE_LEN: usize = 20;

/// FramelessQOA (docs/re/audio.md; `tools/kfc/kfc/sound.py` `decode_qoa`): one LMS predictor per channel, started at
/// history 0 and weights {0, 0, -(1 << 13), 1 << 14}, never reset; a slice is a little-endian u64 of 20 samples of one
/// channel (scale factor index in bits 63..60, then twenty 3-bit residuals), slices interleaved by channel. Returns the
/// interleaved samples; None when the data is short.
pub fn decode_qoa(data: &[u8], frames: usize, channels: usize) -> Option<Vec<i16>> {
    if channels == 0 {
        return None;
    }
    let slices = frames.div_ceil(SLICE_LEN);
    if data.len() < slices.checked_mul(8 * channels)? {
        return None;
    }
    let dq: Vec<[i32; 8]> = SCALEFACTORS
        .iter()
        .map(|&sf| DQ_BASE.map(|q| (sf as f64 * q).round() as i32))
        .collect();
    let mut out = vec![0i16; frames * channels];
    for c in 0..channels {
        let (mut h, mut w) = ([0i32; 4], [0i32, 0, -(1 << 13), 1 << 14]);
        let mut n = 0;
        for i in 0..slices {
            let at = (i * channels + c) * 8;
            let s = u64::from_le_bytes(data[at..at + 8].try_into().ok()?);
            let table = &dq[(s >> 60) as usize];
            for k in 0..SLICE_LEN {
                let r = table[((s >> (57 - 3 * k)) & 7) as usize];
                let sum: i64 = (0..4).map(|j| h[j] as i64 * w[j] as i64).sum();
                let v = ((sum as i32) >> 13).wrapping_add(r).clamp(-32768, 32767);
                let d = r >> 4;
                for j in 0..4 {
                    w[j] = w[j].wrapping_add(if h[j] < 0 { -d } else { d });
                }
                h = [h[1], h[2], h[3], v];
                if n < frames {
                    out[n * channels + c] = v as i16;
                }
                n += 1;
            }
        }
    }
    Some(out)
}

/// A 16-bit PCM WAV file of interleaved samples.
pub fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&channels.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    b.extend_from_slice(&(channels * 2).to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&s.to_le_bytes());
    }
    b
}

/// The WAV file of a voice sample.
pub fn wav_of(kfc: &Kfc, s: &Sound) -> Result<Vec<u8>> {
    let raw = match &s.streamed {
        Some(h) if s.inline.is_empty() => kfc.read_content(h)?,
        _ => s.inline.clone(),
    };
    let samples = if s.qoa {
        decode_qoa(&raw, s.frames, s.channels)
    } else {
        raw.get(..s.frames * s.channels * 2).map(|b| {
            b.chunks_exact(2)
                .map(|x| i16::from_le_bytes([x[0], x[1]]))
                .collect()
        })
    };
    let samples = samples
        .ok_or_else(|| Error::new(ErrorCode::Parse, format!("{}: short sound data", s.name)))?;
    Ok(wav(s.rate, s.channels as u16, &samples))
}

// ---------------------------------------------------------------- the plan

/// A file of `looks/`.
pub enum LookJob {
    /// A picture, fitted into (w, h) (never upscaled).
    Picture {
        tex: UiTexture,
        max: (u32, u32),
        out: PathBuf,
    },
    Voice {
        sound: Sound,
        out: PathBuf,
    },
}

/// The files of `looks/` under `staging`, from the client's UI bundle, and why a part of it is left out (for
/// `.source.json` `missing`). Errors: no reflection for these types, a layout the exe and data disagree on, no bundle. A
/// choice without its picture or sound is left out.
pub fn plan(
    kfc: &Kfc,
    t: &TypeDb,
    textures: &[UiTexture],
    staging: &Path,
) -> Result<(Vec<LookJob>, Vec<String>)> {
    let l = layout(t, kfc)?;
    let th = fnv1a32(BUNDLE.as_bytes());
    let ix = kfc
        .resources_of_type(th)
        .into_iter()
        .find(|(_, k)| k.part == 0 && k.guid_text() == UI_BUNDLE)
        .map(|(ix, _)| ix)
        .ok_or_else(|| unsupported("no UI bundle"))?;
    let bundle = kfc.read(ix)?;
    let o = options(&bundle, &l).ok_or_else(|| {
        Error::new(
            ErrorCode::Parse,
            "The creator's lists run outside the UI bundle.",
        )
    })?;
    let by_guid: HashMap<[u8; 16], &UiTexture> = textures
        .iter()
        .filter(|t| t.key.part == 0 && t.texture_2d && t.format.is_some())
        .map(|t| (t.key.guid, t))
        .collect();
    let dir = staging.join(DIR);
    let mut jobs = Vec::new();
    for (kind, list, max) in [
        ("preset", &o.presets, PRESET_MAX),
        ("hair", &o.hair, (STYLE_SIZE, STYLE_SIZE)),
        ("beard", &o.beard, (STYLE_SIZE, STYLE_SIZE)),
    ] {
        for (id, g) in list {
            if let Some(tex) = by_guid.get(g) {
                jobs.push(LookJob::Picture {
                    tex: (*tex).clone(),
                    max,
                    out: dir.join(kind).join(format!("{id:08x}.webp")),
                });
            }
        }
    }
    // a voice the game's data plays differently next build is no reason to drop the pictures
    let mut notes = Vec::new();
    match voice_sounds(kfc, t, &o.voices) {
        Ok(voices) => {
            for (id, sound) in voices {
                jobs.push(LookJob::Voice {
                    sound,
                    out: dir.join("voice").join(format!("{id:08x}.wav")),
                });
            }
        }
        Err(e) => notes.push(format!("voice clips: {}", e.message)),
    }
    Ok((jobs, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qoa_decodes_the_reference_encoders_output() {
        // 45 mono frames of 8000 * sin(i / 3), encoded by tools/kfc/kfc/sound.py encode_qoa; its decode_qoa gives these
        let data = [
            0x41, 0x84, 0x30, 0x0a, 0xb2, 0xad, 0x89, 0x71, 0xd9, 0x00, 0x10, 0x94, 0xa0, 0x2c,
            0x2d, 0x4e, 0, 0, 0, 0, 0, 0, 0xed, 0x3e,
        ];
        let want: [i16; 45] = [
            228, 2584, 4762, 6834, 7743, 7974, 7388, 5804, 3593, 1223, -1626, -3857, -6266, -7148,
            -7840, -7838, -6531, -4761, -2212, 537, 2885, 5226, 6931, 7799, 7955, 7162, 5521, 3379,
            792, -1870, -4351, -6237, -7618, -8019, -7598, -6323, -4251, -1798, 784, 3381, 5501,
            7109, 7928, 7809, 6904,
        ];
        assert_eq!(decode_qoa(&data, 45, 1).unwrap(), want);
        assert!(decode_qoa(&data[..16], 45, 1).is_none(), "short data");
        assert!(decode_qoa(&data, 45, 0).is_none());
        // two channels: the slices interleave, each channel its own predictor
        let mut two = Vec::new();
        for i in 0..3 {
            two.extend_from_slice(&data[i * 8..i * 8 + 8]);
            two.extend_from_slice(&data[i * 8..i * 8 + 8]);
        }
        let st = decode_qoa(&two, 45, 2).unwrap();
        assert!(
            st.chunks_exact(2)
                .zip(want)
                .all(|(p, w)| p[0] == w && p[1] == w)
        );
    }

    #[test]
    fn wav_header() {
        let b = wav(48000, 1, &[1, -2]);
        assert_eq!(&b[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), 36 + 4);
        assert_eq!(&b[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 48000);
        assert_eq!(u32::from_le_bytes(b[28..32].try_into().unwrap()), 96000);
        assert_eq!(&b[36..40], b"data");
        assert_eq!(&b[44..], &[1, 0, 0xfe, 0xff]);
    }

    #[test]
    fn options_read_the_creator_lists() {
        // a bundle of four BlobArrays at 0, 8, 16, 24 (each {rel, count}), then the elements: presets 48 B {id @0, image @16},
        // styles 40 B {id @8, image @24}, voices 16 B {id @0}
        let lay = Lay {
            presets: List {
                off: 0,
                stride: 48,
                id: 0,
                image: Some(16),
            },
            hair: List {
                off: 8,
                stride: 40,
                id: 8,
                image: Some(24),
            },
            beard: List {
                off: 16,
                stride: 40,
                id: 8,
                image: Some(24),
            },
            voices: List {
                off: 24,
                stride: 16,
                id: 0,
                image: None,
            },
        };
        let mut b = vec![0u8; 32];
        let g = |n: u8| [n; 16];
        let put = |b: &mut Vec<u8>, at: usize, els: Vec<Vec<u8>>| {
            let start = b.len();
            b[at..at + 4].copy_from_slice(&((start - at) as i32).to_le_bytes());
            b[at + 4..at + 8].copy_from_slice(&(els.len() as u32).to_le_bytes());
            for e in els {
                b.extend(e);
            }
        };
        let preset = |id: u8, im: u8| [g(id).to_vec(), g(im).to_vec(), vec![0; 16]].concat();
        let style = |id: [u8; 16], im: u8| [vec![9; 8], id.to_vec(), g(im).to_vec()].concat();
        put(&mut b, 0, vec![preset(1, 2), preset(3, 4)]);
        put(&mut b, 8, vec![style(g(5), 6)]);
        put(&mut b, 16, vec![style([0; 16], 7), style(g(8), 9)]);
        put(&mut b, 24, vec![g(10).to_vec()]);
        let o = options(&b, &lay).unwrap();
        assert_eq!(
            o.presets,
            vec![(fnv1a32(&g(1)), g(2)), (fnv1a32(&g(3)), g(4))]
        );
        assert_eq!(o.hair, vec![(fnv1a32(&g(5)), g(6))]);
        assert_eq!(
            o.beard,
            vec![(0, g(7)), (fnv1a32(&g(8)), g(9))],
            "a null item is the beard None, id 0"
        );
        assert_eq!(o.voices, vec![(fnv1a32(&g(10)), g(10))]);
        // a list that runs past the end is refused
        let short = &b[..b.len() - 1];
        assert!(options(short, &lay).is_none());
    }
}
