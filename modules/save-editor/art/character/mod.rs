//! Character art (Game art kind `character`): every creator look's meshes, textures, colours, cameras and the creator's
//! still pose, from the player's own client, read-only, into `<data>/character-assets/` for the launcher's 3D character
//! preview (route A of the dev33 character preview study). The data contract the launcher reads is
//! docs/kiln/launcher/character-art.md (FORMAT): `index.json`, `geo/<model>.bin`, `tex/<texture>.ktx2|.webp`,
//! `grad/<colour>.webp`.
//!
//! Reads by field name through the exe's reflection ([`super::blob`]), after checking that the exe and the `.kfc` agree
//! on every resource type's layout hash: a changed layout stops the kind with a reason, never garbage. A game folder whose
//! archive a mod loader patched is read through the originals it kept ([`Kfc::open_unpatched`]). Formats: docs/re/models.md
//! (RenderModel, skins), docs/re/building.md 3.2-3.4 (worn-model choice, masks, blend shapes); the spike this ports is
//! `tools/charpreview/extract.py` (branch dev33/char-preview-study).

pub mod anim;
pub mod ktx2;
pub mod mesh;

use super::blob::{Decoder, Value};
use super::kfc::{ContentHash, Kfc, fnv1a32, guid_text};
use super::looks::id_of;
use super::refl::{K_STATIC_ARRAY, K_STRUCT, TypeDb};
use super::texture::{self, Format};
use super::work::{run_parallel, write_file};
use super::{GameSource, SourceInfo, clean_leftovers, refuse_inside_game, swap_in, write_source};
use crate::art::Progress;
use crate::art::{Error, ErrorCode, Result};
use anim::{DefaultPose, M4};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Mutex;

/// Bump when the output changes: art made by an older recipe shows as outdated.
pub const RECIPE: u32 = 2;
/// The data contract's version (`index.json` `format`).
pub const FORMAT: u32 = 1;
pub const INDEX: &str = "index.json";
/// The folders this kind replaces as a whole.
pub const DIRS: [&str; 3] = ["geo", "tex", "grad"];
/// The largest texture side kept (owner 12-19: all character art at 1024).
pub const TEX_CAP: u32 = 1024;
/// The largest side of the decoded WebP fallback.
pub const FALLBACK_CAP: u32 = 512;
/// `keen::PbrRfxRenderMaterial` layout the texture role table was measured on (clients 26404966 .. 27410447).
pub const PBR_LAYOUT: u32 = 0x1220_f31f;
/// `keen::JointAnimation` layout of the clip codec.
pub const CLIP_LAYOUT: u32 = 0x6f67_dedc;

/// The creator's preset collection and the client's UI bundle (the same GUIDs in every measured build).
pub const COLLECTION: &str = "a1bea7fc-2122-4dd3-a471-2b815a65134b";
pub const UI_BUNDLE: &str = super::looks::UI_BUNDLE;
/// The creator's UI idle clip `Idle_Ui_FullBody` (graph 21319e83, node 1422) and its `animationGenderAlternative`.
pub const IDLE_MALE: &str = "dfce565d-b089-4104-a888-6f08a40f2e5a";
pub const IDLE_FEMALE: &str = "44eb186f-839c-4726-872a-80c26960760a";

const T_COLLECTION: &str = "keen::CharacterPresetCollection";
const T_BUNDLE: &str = "keen::FbUiBundle";
const T_ITEM: &str = "keen::ItemInfo";
const T_MODEL: &str = "keen::RenderModel";
const T_MATERIAL: &str = "keen::RenderMaterialResource";
const T_PBR: &str = "keen::PbrRfxRenderMaterial";
const T_TEXTURE: &str = "keen::RenderTextureResource";
const T_HIERARCHY: &str = "keen::ModelHierarchyResource";
const T_CLIP: &str = "keen::JointAnimation";

/// Extraction settings.
#[derive(Debug, Clone)]
pub struct CharacterOptions {
    pub tex_cap: u32,
    pub fallback_cap: u32,
    /// Worker threads (None: the machine's parallelism, at most 8).
    pub threads: Option<usize>,
}

impl Default for CharacterOptions {
    fn default() -> Self {
        CharacterOptions {
            tex_cap: TEX_CAP,
            fallback_cap: FALLBACK_CAP,
            threads: None,
        }
    }
}

const JAWS: [&str; 16] = [
    "Jaw01", "Jaw02", "Jaw03", "Jaw04", "Jaw05", "Jaw06", "Jaw07", "Jaw08", "Jaw09", "Jaw10",
    "Jaw11", "Jaw12", "Jaw13", "Jaw14", "Jaw15", "Jaw16",
];
/// The preset parts and the model choice's slot masks (docs/re/building.md "Per frame" step 3; the spike's `SLOT_MASK`):
/// (part = `CharacterPreset.references` field, the hideMask name that hides it). The slot mask is [`slot_mask`], plus
/// `Shield` on the [`SHIELD_PARTS`] unless the worn item's own hideMask names `Shield` (client 0xe8fe00).
const PARTS: [(&str, Option<&str>); 19] = [
    ("head", Some("BodyPart_Head")),
    ("hair", Some("BodyPart_Hair")),
    ("beard", Some("BodyPart_Beard")),
    ("neck", Some("BodyPart_Neck")),
    ("collar", Some("BodyPart_Collar")),
    ("chest", Some("BodyPart_Chest")),
    ("waist", Some("BodyPart_Waist")),
    ("crotch", Some("BodyPart_Crotch")),
    ("upperArms", Some("BodyPart_UpperArms")),
    ("lowerArms", Some("BodyPart_LowerArms")),
    ("hands", Some("BodyPart_Hands")),
    ("upperLegs", Some("BodyPart_UpperLegs")),
    ("lowerLegs", Some("BodyPart_LowerLegs")),
    ("feet", Some("BodyPart_Feet")),
    ("armourHead", None),
    ("armourUpperBody", None),
    ("armourArms", None),
    ("armourLowerBody", None),
    ("armourFeet", None),
];

/// The parts whose slot mask also takes `Shield` unless the item hides the shield.
const SHIELD_PARTS: [&str; 2] = ["armourUpperBody", "armourArms"];

fn slot_mask(part: &str) -> Vec<&'static str> {
    match part {
        "hair" => vec!["Female", "Hat", "Hood"],
        "beard" => std::iter::once("Female").chain(JAWS).collect(),
        "armourUpperBody" => vec!["Female", "Tight", "ArmsTight01"],
        "armourLowerBody" => vec![
            "Female",
            "NoArmor",
            "LegsBeltTight",
            "LegsFeetTight",
            "LegsFeetTight01",
        ],
        _ => vec!["Female"],
    }
}

/// `PbrRfxRenderMaterial` texture slots, byte offset in the block → role (measured on layout [`PBR_LAYOUT`], study 3.3).
const PBR_ROLES: [(u64, &str); 22] = [
    (0x04, "blend"),
    (0x14, "albedo"),
    (0x18, "albedo1"),
    (0x1c, "normal"),
    (0x20, "normal1"),
    (0x24, "emissive"),
    (0x28, "emissive1"),
    (0x2c, "params"),
    (0x30, "params1"),
    (0x34, "height"),
    (0x38, "height1"),
    (0x4c, "aniso"),
    (0x50, "aniso1"),
    (0x70, "tint0"),
    (0x74, "tint1"),
    (0x78, "tint2"),
    (0x80, "tint0_1"),
    (0x84, "tint1_1"),
    (0x88, "tint2_1"),
    (0xa4, "translucency"),
    (0xb8, "overlayNormal"),
    (0xbc, "overlayAo"),
];

fn role_of(offset: u64) -> String {
    PBR_ROLES
        .iter()
        .find(|(o, _)| *o == offset)
        .map_or_else(|| format!("slot{offset:#x}"), |(_, r)| r.to_string())
}

fn unsupported(what: impl Into<String>) -> Error {
    Error::new(
        ErrorCode::Unsupported,
        format!("Character art: {}", what.into()),
    )
}

fn hex8(v: u32) -> String {
    format!("{v:08x}")
}

/// The game's 8-digit id of a GUID (FNV-1a-32 of its bytes; 0 for the null GUID).
pub fn id8(g: &[u8; 16]) -> String {
    hex8(id_of(g))
}

fn guid_of(text: &str) -> [u8; 16] {
    *::kfc::guid::Guid::parse(text)
        .expect("a constant GUID")
        .data()
}

/// Exe and data must describe the same layout of `name`.
pub fn same_layout(t: &TypeDb, kfc: &Kfc, name: &str) -> Result<u32> {
    let data = kfc.bundle(fnv1a32(name.as_bytes())).map(|b| b.layout);
    let Some(data) = data else {
        return Err(unsupported(format!("no {name} in this game's data")));
    };
    match t.get(name).map(|r| r.layout) {
        Some(exe) if exe == data => Ok(data),
        exe => Err(Error::new(ErrorCode::Conflict, format!("Character art: the game's exe and data disagree on {name} (a game update in progress, or a changed format).")).with_detail(json!({"type": name, "exeLayout": exe, "kfcLayout": data}))),
    }
}

fn content_hash(v: &Value) -> Option<ContentHash> {
    let ch = ContentHash {
        size: v.get("size").u32()?,
        h: [
            v.get("hash0").u32()?,
            v.get("hash1").u32()?,
            v.get("hash2").u32()?,
        ],
    };
    (!ch.is_null()).then_some(ch)
}

/// The resources of the types the extraction reads, by GUID (part 0).
struct Game<'a> {
    kfc: &'a Kfc,
    types: &'a TypeDb,
    dec: Decoder<'a>,
    idx: HashMap<&'static str, HashMap<[u8; 16], usize>>,
}

impl<'a> Game<'a> {
    fn new(kfc: &'a Kfc, types: &'a TypeDb) -> Game<'a> {
        let mut idx = HashMap::new();
        for ty in [
            T_COLLECTION,
            T_BUNDLE,
            T_ITEM,
            T_MODEL,
            T_MATERIAL,
            T_TEXTURE,
            T_HIERARCHY,
            T_CLIP,
        ] {
            let m = kfc
                .resources_of_type(fnv1a32(ty.as_bytes()))
                .into_iter()
                .filter(|(_, k)| k.part == 0)
                .map(|(ix, k)| (k.guid, ix))
                .collect();
            idx.insert(ty, m);
        }
        Game {
            kfc,
            types,
            dec: Decoder::new(types),
            idx,
        }
    }
    fn raw(&self, ty: &'static str, g: &[u8; 16]) -> Result<Option<Vec<u8>>> {
        match self.idx.get(ty).and_then(|m| m.get(g)) {
            Some(&ix) => self.kfc.read(ix).map(Some),
            None => Ok(None),
        }
    }
    fn get(&self, ty: &'static str, g: &[u8; 16]) -> Result<Option<Value>> {
        match self.raw(ty, g)? {
            Some(b) => self.dec.decode(ty, &b).map(Some),
            None => Ok(None),
        }
    }
    /// The resource with GUID `fast`, else the only one of its type.
    fn one(&self, ty: &'static str, fast: &str) -> Result<Vec<u8>> {
        if let Some(b) = self.raw(ty, &guid_of(fast))? {
            return Ok(b);
        }
        let m = &self.idx[ty];
        match m.values().next() {
            Some(&ix) if m.len() == 1 => self.kfc.read(ix),
            _ => Err(unsupported(format!("no {ty} {fast} in this game's data"))),
        }
    }
}

fn rgb(v: &Value, k: f64) -> Option<[f64; 3]> {
    Some([
        v.get("red").f64()? * k,
        v.get("green").f64()? * k,
        v.get("blue").f64()? * k,
    ])
}

fn knowledge(v: &Value) -> String {
    hex8(
        v.at("knowledgeRequirementQuery.knowledgeOrQueryId")
            .u32()
            .unwrap_or(0),
    )
}

/// A colour preset's entry (without `kinds`/`number`, which the lists add) and its gradient texture GUID.
fn color_entry(c: &Value) -> (Map<String, Json>, Option<[u8; 16]>) {
    let mut e = Map::new();
    let col = c.get("color");
    let k = col
        .get("intensity")
        .f64()
        .filter(|x| *x != 0.0)
        .unwrap_or(1.0);
    let lin = rgb(col, k);
    e.insert("color".into(), json!(lin));
    e.insert(
        "tint".into(),
        json!(lin.map(|l| l.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8))),
    );
    e.insert("ui".into(), json!(rgb(c.get("uiDisplayColor"), 1.0)));
    e.insert("gradient".into(), Json::Null);
    e.insert("knowledge".into(), json!(knowledge(c)));
    (e, c.get("colorGradient").guid_set())
}

fn view_entry(v: &Value) -> Option<Json> {
    let l = v.get("lookAt").vec3()?;
    Some(json!({
        "lookAt": [-l[0], l[1], l[2]], "distance": v.get("distance").f64(), "pitch": v.get("pitch").f64(),
        "yaw": v.get("yaw").f64(), "fov": v.get("fov").f64(), "mirrored": true,
    }))
}

/// A material texture to write.
#[derive(Debug, Clone)]
struct TexInfo {
    id: String,
    format: String,
    w: u32,
    h: u32,
    levels: u32,
    content: ContentHash,
}

/// A material's entry and the textures its maps name (role → texture id).
struct MaterialOut {
    entry: Map<String, Json>,
    maps: BTreeMap<String, String>,
    textures: Vec<TexInfo>,
}

/// The dotted reflection path of the field at `offset` inside `ty` (`albedoTintShaderData[0].maskMaps[1]`).
fn field_path_at(t: &TypeDb, ty: &str, offset: u64) -> Option<String> {
    let mut cur = t.resolve(t.get(ty)?);
    let mut off = offset;
    let mut path = String::new();
    for _ in 0..8 {
        match cur.kind {
            K_STRUCT => {
                let mut chain = vec![cur];
                let mut base = cur;
                while let Some(b) = base
                    .inner
                    .as_deref()
                    .and_then(|n| t.get(n))
                    .filter(|b| b.kind == K_STRUCT)
                {
                    chain.push(b);
                    base = b;
                }
                let f = chain.iter().flat_map(|c| c.fields.iter()).find(|f| {
                    let size = f
                        .type_name
                        .as_deref()
                        .and_then(|n| t.get(n))
                        .map_or(0, |r| t.resolve(r).size as u64);
                    off >= f.offset && off < f.offset + size.max(1)
                })?;
                if !path.is_empty() {
                    path.push('.');
                }
                path.push_str(&f.name);
                off -= f.offset;
                cur = t.resolve(t.get(f.type_name.as_deref()?)?);
            }
            K_STATIC_ARRAY => {
                let el = t.resolve(t.get(cur.inner.as_deref()?)?);
                let es = el.size.max(1) as u64;
                path.push_str(&format!("[{}]", off / es));
                off %= es;
                cur = el;
            }
            _ => return (off == 0).then_some(path),
        }
    }
    Some(path)
}

/// `keen::PbrMaterialFlags` by bit. The client's reflection types the block's `flags` as a plain integer (client
/// 27410447), so the names come from here (dev33 char-preview-study REPORT 3.3, the spike's extract.py `PBR_FLAGS`); the
/// block layout they belong to is pinned by [`PBR_LAYOUT`]. A bit past the table is `#<bit>`, as the decoder names one.
pub const PBR_FLAGS: [&str; 15] = [
    "EnableDissolve",
    "EnableHashedAlpha",
    "EnableGradientMap",
    "SampleAo",
    "SampleOpacity",
    "EnableContactShadows",
    "EnableAnisotropicSpecular",
    "FlipBackfaceNormals",
    "MultiplyAlphaByVertexAlpha",
    "DisableFrostShader",
    "DisableSnowShader",
    "DisableWetnessShader",
    "EnableFrostShaderGlitter",
    "LegacyTranslucency",
    "FoliageTranslucency",
];

/// The block's PBR flags by name: the exe's own names when it reflects them as a bitmask, else the bits by [`PBR_FLAGS`].
pub(crate) fn pbr_flags(v: &Value) -> Vec<String> {
    match v {
        Value::Flags(names, _) => names.clone(),
        _ => v
            .u64()
            .map(|bits| {
                (0..64)
                    .filter(|i| bits >> i & 1 == 1)
                    .map(|i| {
                        PBR_FLAGS
                            .get(i)
                            .map_or_else(|| format!("#{i}"), |n| n.to_string())
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// `ItemInfo`'s own colours: `{color0, color1, color2, isSet}`, each a `keen::Color` packed 0xAABBGGRR (red in the low
/// byte), the values a vanilla dye carries too (docs/re/building.md 3.2 step 4, 3.2.1).
const ITEM_COLORS: &str = "itemColorCombinationSetup";

/// An item's three tint colours as RGB bytes when it sets them (`isSet`), else None. The client copies them by value into
/// the slot's instance (`RenderEquipment.colors[slot]`, `RenderInstanceData` +96/+100/+104) and the shader multiplies
/// them, as bytes/255, into tint masks 0..2 (char-preview-study REPORT 3.5, 3.6 step 1): the same unit as a colour
/// preset's `tint`. Alpha is not read by the shader and is left out.
pub(crate) fn item_tints(v: &Value) -> Option<[[u8; 3]; 3]> {
    if !v.get("isSet").u64().is_some_and(|x| x != 0) {
        return None;
    }
    let c = |n: &str| {
        let x = v.get(n);
        match x.u32() {
            Some(c) => Some([c as u8, (c >> 8) as u8, (c >> 16) as u8]),
            // a Color reflected as channels rather than one packed number
            None => Some([
                x.get("r").u32()? as u8,
                x.get("g").u32()? as u8,
                x.get("b").u32()? as u8,
            ]),
        }
    };
    Some([c("color0")?, c("color1")?, c("color2")?])
}

/// The drawn layer of a per-layer block field (`texCoordScaling[2]`, `constantReflectance[2]`,
/// `albedoTintShaderData[2]`: layer 0), or the value itself when it is not an array.
pub(crate) fn layer0(v: &Value) -> &Value {
    v.items().first().unwrap_or(v)
}

fn material(g: &Game, guid: &[u8; 16], v: &Value) -> Result<MaterialOut> {
    let name = v.get("debugName").str().unwrap_or("").to_string();
    let effect = v.get("effectId").name().unwrap_or("").to_string();
    let mut e = Map::new();
    e.insert("guid".into(), json!(guid_text(guid)));
    e.insert("name".into(), json!(name));
    e.insert("effect".into(), json!(effect));
    let mut out = MaterialOut {
        entry: e,
        maps: BTreeMap::new(),
        textures: Vec::new(),
    };
    if effect != "Pbr" {
        return Err(unsupported(format!(
            "material {name}: effect {effect:?} (only Pbr is drawn)"
        )));
    }
    let sig = v.get("dataTypeSignature").u32().unwrap_or(0);
    let exe = g.types.get(T_PBR).map(|r| r.layout);
    if sig != PBR_LAYOUT || exe != Some(PBR_LAYOUT) {
        return Err(unsupported(format!(
            "material {name}: parameter block layout {sig:#010x} (exe {:#010x}), known {PBR_LAYOUT:#010x}",
            exe.unwrap_or(0)
        )));
    }
    let raw = v.get("data").bytes().unwrap_or(&[]);
    let blk = g
        .dec
        .decode(T_PBR, raw)
        .map_err(|e| unsupported(format!("material {name}: {}", e.message)))?;
    let tint0 = layer0(blk.get("albedoTintShaderData"));
    let tcs = layer0(blk.get("texCoordScaling"));
    let e = &mut out.entry;
    e.insert("flags".into(), json!(pbr_flags(blk.get("flags"))));
    e.insert(
        "tintBits".into(),
        json!(tint0.get("enableLayerBitMask").u64()),
    );
    e.insert(
        "texCoordScaling".into(),
        json!([tcs.get("x").f64(), tcs.get("y").f64()]),
    );
    e.insert(
        "constantReflectance".into(),
        json!(layer0(blk.get("constantReflectance")).f64()),
    );
    e.insert(
        "albedoVertexColorSwizzle".into(),
        json!(blk.get("multiplyAlbedoVertexColorChannelSwizzle").u64()),
    );
    let mut slots = Map::new();
    for im in v.get("images").items() {
        let off = im.get("dataOffset").u64().unwrap_or(u64::MAX);
        let role = role_of(off);
        let t = im.get("texture");
        let Some(content) = content_hash(t.at("content.hash")) else {
            continue;
        };
        let ti = TexInfo {
            id: format!("{:08x}{:08x}", content.h[0], content.h[1]),
            format: t.get("format").name().unwrap_or("").to_string(),
            w: t.get("width").u32().unwrap_or(0),
            h: t.get("height").u32().unwrap_or(0),
            levels: t.get("levelCount").u32().unwrap_or(1).max(1),
            content,
        };
        if let Some(p) = field_path_at(g.types, T_PBR, off) {
            slots.insert(role.clone(), json!(p));
        }
        out.maps.insert(role, ti.id.clone());
        out.textures.push(ti);
    }
    e.insert("slots".into(), Json::Object(slots));
    e.insert("block".into(), blk.to_json());
    Ok(out)
}

/// A decoded skeleton for the pose.
struct Skel {
    id: String,
    parents: Vec<i32>,
    names: Vec<u32>,
    inverse_bind: Vec<M4>,
    rest: DefaultPose,
    /// What the clip sampler fills untouched joints with (the packed `defaultPose` the game's sampler reads, else `rest`).
    sampler_default: DefaultPose,
    hierarchy_hash: u64,
}

fn quat(v: &Value) -> Option<[f64; 4]> {
    Some([
        v.get("x").f64()?,
        v.get("y").f64()?,
        v.get("z").f64()?,
        v.get("w").f64()?,
    ])
}
fn v3(v: &Value) -> Option<[f64; 3]> {
    Some([v.get("x").f64()?, v.get("y").f64()?, v.get("z").f64()?])
}

/// A `keen::Matrix43` (columns x, y, z, then the translation) as a row-major 4x4.
fn matrix43(v: &Value) -> Option<M4> {
    let (r, p) = (v.get("rot"), v3(v.get("pos"))?);
    let (x, y, z) = (v3(r.get("x"))?, v3(r.get("y"))?, v3(r.get("z"))?);
    let mut m = anim::IDENTITY;
    for a in 0..3 {
        m[a] = [x[a], y[a], z[a], p[a]];
    }
    Some(m)
}

fn skeleton(g: &Game, id: &str, v: &Value, raw: &[u8]) -> Result<Skel> {
    let bad = |w: &str| Error::new(ErrorCode::Parse, format!("skeleton {id}: {w}"));
    let n = v
        .get("jointCount")
        .usize()
        .ok_or_else(|| bad("no jointCount"))?;
    let parents: Vec<i32> = v
        .get("jointParentIndices")
        .items()
        .iter()
        .map(|p| match p.u64() {
            Some(0xffff) | None => -1,
            Some(x) => x as i32,
        })
        .collect();
    let names: Vec<u32> = v
        .get("jointNames")
        .items()
        .iter()
        .map(|x| x.u32().unwrap_or(0))
        .collect();
    let inverse_bind = v
        .get("skinToJointMatrices")
        .items()
        .iter()
        .map(matrix43)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| bad("skinToJointMatrices"))?;
    let mut rest = DefaultPose::default();
    for j in v.get("defaultPoseJoints").items() {
        rest.rot
            .push(quat(j.get("orientation")).ok_or_else(|| bad("defaultPoseJoints"))?);
        rest.pos
            .push(v3(j.get("position")).ok_or_else(|| bad("defaultPoseJoints"))?);
        rest.scl
            .push(v3(j.get("scale")).ok_or_else(|| bad("defaultPoseJoints"))?);
    }
    // the game pads the default joints to a multiple of 4 (102 joints, 104 entries): the first n are the joints'
    if rest.rot.len() > n {
        rest.rot.truncate(n);
        rest.pos.truncate(n);
        rest.scl.truncate(n);
    }
    if parents.len() != n || inverse_bind.len() != n || rest.rot.len() != n {
        return Err(bad(&format!(
            "{n} joints, {} parents, {} inverse binds, {} default joints",
            parents.len(),
            inverse_bind.len(),
            rest.rot.len()
        )));
    }
    // the packed defaultPose (orientations, positions, scales of `aligned` float4 each) when it reads as that
    let packed = (|| {
        let (off, ft) = g.types.path(T_HIERARCHY, "defaultPose")?;
        let arr = g.types.resolve(ft?);
        let el = g.types.resolve(g.types.get(arr.inner.as_deref()?)?);
        let o = off as usize;
        let rel = i32::from_le_bytes(raw.get(o..o + 4)?.try_into().ok()?) as i64;
        let count = u32::from_le_bytes(raw.get(o + 4..o + 8)?.try_into().ok()?) as usize;
        let bytes = count.checked_mul(el.size as usize)?;
        let aligned = bytes / 48;
        if bytes % 48 != 0 || aligned < n {
            return None;
        }
        let base = usize::try_from(o as i64 + rel).ok()?;
        let f = |k: usize| {
            raw.get(base + 4 * k..base + 4 * k + 4)
                .map(|x| f32::from_le_bytes(x.try_into().unwrap()) as f64)
        };
        let mut d = DefaultPose::default();
        for i in 0..n {
            d.rot
                .push([f(4 * i)?, f(4 * i + 1)?, f(4 * i + 2)?, f(4 * i + 3)?]);
            d.pos.push([
                f(4 * (aligned + i))?,
                f(4 * (aligned + i) + 1)?,
                f(4 * (aligned + i) + 2)?,
            ]);
            d.scl.push([
                f(4 * (2 * aligned + i))?,
                f(4 * (2 * aligned + i) + 1)?,
                f(4 * (2 * aligned + i) + 2)?,
            ]);
        }
        Some(d)
    })();
    Ok(Skel {
        id: id.to_string(),
        hierarchy_hash: anim::hierarchy_hash(&names),
        sampler_default: packed.unwrap_or_else(|| rest.clone()),
        parents,
        names,
        inverse_bind,
        rest,
    })
}

fn trs_json(q: [f64; 4], t: [f64; 3], s: [f64; 3]) -> Json {
    let q = anim::mirror_quat(q);
    json!({"t": [-t[0] as f32, t[1] as f32, t[2] as f32], "r": q.map(|x| x as f32), "s": s.map(|x| x as f32)})
}

fn skeleton_json(guid: &[u8; 16], s: &Skel) -> Json {
    json!({
        "guid": guid_text(guid),
        "jointCount": s.parents.len(),
        "parents": s.parents,
        "nameHashes": s.names.iter().map(|n| hex8(*n)).collect::<Vec<_>>(),
        "hierarchyHash": format!("{:016x}", s.hierarchy_hash),
        "inverseBind": s.inverse_bind.iter().map(|m| anim::col_major(&anim::mirror(m))).collect::<Vec<_>>(),
        "rest": (0..s.parents.len()).map(|i| trs_json(s.rest.rot[i], s.rest.pos[i], s.rest.scl[i])).collect::<Vec<_>>(),
    })
}

/// The creator's still pose from a clip: per joint the parent-relative transform and the skin matrix (mirrored).
fn pose(g: &Game, clip_guid: &str, skels: &[Skel]) -> std::result::Result<Json, String> {
    let layout = g.kfc.bundle(fnv1a32(T_CLIP.as_bytes())).map(|b| b.layout);
    if layout != Some(CLIP_LAYOUT) {
        return Err(format!(
            "JointAnimation layout {:#010x}, the codec reads {CLIP_LAYOUT:#010x}",
            layout.unwrap_or(0)
        ));
    }
    if let Some(exe) = g
        .types
        .get(T_CLIP)
        .map(|r| r.layout)
        .filter(|l| *l != CLIP_LAYOUT)
    {
        return Err(format!("the exe's JointAnimation layout is {exe:#010x}"));
    }
    let raw = g
        .raw(T_CLIP, &guid_of(clip_guid))
        .map_err(|e| e.message)?
        .ok_or_else(|| format!("no clip {clip_guid} in this game's data"))?;
    let clip = anim::parse(&raw).ok_or_else(|| format!("clip {clip_guid} does not decode"))?;
    let s = skels
        .iter()
        .find(|s| s.hierarchy_hash == clip.hierarchy_hash)
        .ok_or_else(|| {
            format!(
                "clip {clip_guid}: no extracted skeleton has its hierarchy hash {:016x}",
                clip.hierarchy_hash
            )
        })?;
    if clip.joint_count as usize != s.parents.len() {
        return Err(format!(
            "clip {clip_guid}: {} joints, skeleton {} has {}",
            clip.joint_count,
            s.id,
            s.parents.len()
        ));
    }
    let local = anim::sample(&clip, 0.0, &s.sampler_default)
        .ok_or_else(|| format!("clip {clip_guid}: sampling failed"))?;
    let glob = anim::globals(&s.parents, &local);
    let n = s.parents.len();
    Ok(json!({
        "clip": clip_guid, "skeleton": s.id, "time": 0.0, "frame": 0, "fps": clip.fps, "frames": clip.frame_count,
        "local": (0..n).map(|i| trs_json(local.rot[i], local.pos[i], local.scl[i])).collect::<Vec<_>>(),
        "skin": (0..n).map(|i| anim::col_major(&anim::mirror(&anim::mul(&glob[i], &s.inverse_bind[i])))).collect::<Vec<_>>(),
    }))
}

/// The two files of a material texture: (entry, KTX2 bytes, WebP bytes). A part that cannot be made is None; both None
/// is an error.
/// The largest texture or gradient side read from the archive (the client's largest character texture is 4096).
const MAX_SIDE: u32 = 8192;
/// The most render data one model may take (the client's whole character set has 30 MB: char-preview-study 3.4).
const MAX_RENDER_DATA: u32 = 256 << 20;

/// Whether WebGL uploads this block-compressed chain (WEBGL_compressed_texture_s3tc, EXT_texture_compression_rgtc and
/// _bptc): the first level a multiple of 4 on both sides, every smaller one 0, 1, 2 or a multiple of 4. Any other
/// size is INVALID_OPERATION (a 1084 texture capped to 542: 542, 271, 135 ...).
fn webgl_block_chain(levels: &[(u32, u32, &[u8])]) -> bool {
    let ok = |x: u32, first: bool| x % 4 == 0 || (!first && x <= 2);
    levels
        .iter()
        .enumerate()
        .all(|(i, (w, h, _))| ok(*w, i == 0) && ok(*h, i == 0))
}

/// Whether a block-compressed level is one colour: every block the same bytes, and that block's 16 texels equal.
fn one_colour(fmt: Format, block: usize, data: &[u8]) -> bool {
    let Some(b0) = data.get(..block) else {
        return false;
    };
    data.chunks_exact(block).all(|b| b == b0)
        && texture::decode(fmt, 4, 4, b0)
            .is_ok_and(|img| img.px.chunks_exact(4).all(|p| p == &img.px[..4]))
}

fn texture_files(
    kfc: &Kfc,
    t: &TexInfo,
    o: &CharacterOptions,
) -> Result<(
    Map<String, Json>,
    Option<Vec<u8>>,
    Option<(Vec<u8>, [u32; 2], &'static str)>,
)> {
    let fmt = Format::from_name(&t.format);
    let vk = ktx2::vk_format(&t.format);
    let Some(fmt) = fmt else {
        return Err(unsupported(format!(
            "texture {}: format {}",
            t.id, t.format
        )));
    };
    if t.w == 0 || t.h == 0 || t.w > MAX_SIDE || t.h > MAX_SIDE {
        return Err(unsupported(format!(
            "texture {}: size {}x{} (at most {MAX_SIDE})",
            t.id, t.w, t.h
        )));
    }
    // no level past 1x1 (the archive's count is any byte); read only the bytes those levels take
    let count = t.levels.min(32 - t.w.max(t.h).leading_zeros());
    let blob = kfc.read_content_prefix(&t.content, Some(fmt.level_offset(t.w, t.h, count).0))?;
    // the levels present in the blob (the mip chain, largest first, tightly packed)
    let mut levels: Vec<(u32, u32, &[u8])> = Vec::new();
    for l in 0..count {
        let (off, w, h) = fmt.level_offset(t.w, t.h, l);
        match blob.get(off..off + fmt.level_size(w, h)) {
            Some(b) => levels.push((w, h, b)),
            None => break,
        }
    }
    if levels.is_empty() {
        return Err(Error::new(
            ErrorCode::Parse,
            format!(
                "texture {}: {} bytes hold no level of {}x{} {}",
                t.id,
                blob.len(),
                t.w,
                t.h,
                t.format
            ),
        ));
    }
    let first = |cap: u32| levels.iter().position(|(w, h, _)| (*w).max(*h) <= cap);
    let top = first(o.tex_cap).ok_or_else(|| {
        let (w, h, _) = levels[levels.len() - 1];
        unsupported(format!(
            "texture {}: no level at or under {} ({}x{} {}, smallest held {w}x{h})",
            t.id, o.tex_cap, t.w, t.h, t.format
        ))
    })?;
    // one colour all over (eyelash and hair params): the game's own levels from 4x4 down draw the same, mips and all
    let flat = fmt
        .block_bytes()
        .is_some_and(|bb| one_colour(fmt, bb, levels[top].2));
    let top = if flat {
        first(4).unwrap_or(top).max(top)
    } else {
        top
    };
    // a block-compressed chain WebGL refuses to upload gets no KTX2 (the fallback stands in, at the cap)
    let ktx = vk
        .filter(|_| fmt.block_bytes().is_none() || webgl_block_chain(&levels[top..]))
        .and_then(|vk| {
            let ls: Vec<&[u8]> = levels[top..].iter().map(|l| l.2).collect();
            ktx2::write(vk, levels[top].0, levels[top].1, &ls)
        });
    let fb = first(if ktx.is_some() {
        o.fallback_cap
    } else {
        o.tex_cap
    })
    .unwrap_or(top)
    .max(top);
    let (fw, fh, data) = levels[fb];
    let webp = texture::decode(fmt, fw, fh, data).ok().and_then(|img| {
        let (bytes, color) = match fmt {
            Format::Bc4 | Format::R8 | Format::R16 => {
                let l: Vec<u8> = img.px.chunks_exact(4).map(|p| p[0]).collect();
                let mut out = Vec::new();
                image_webp::WebPEncoder::new(&mut out)
                    .encode(&l, fw, fh, image_webp::ColorType::L8)
                    .ok()?;
                (out, "l")
            }
            _ => {
                let color = if img.opaque() { "rgb" } else { "rgba" };
                (super::image::encode_webp(&img).ok()?, color)
            }
        };
        Some((bytes, [fw, fh], color))
    });
    if ktx.is_none() && webp.is_none() {
        return Err(Error::new(
            ErrorCode::Parse,
            format!(
                "texture {}: neither KTX2 nor WebP could be made ({})",
                t.id, t.format
            ),
        ));
    }
    let mut e = Map::new();
    e.insert("format".into(), json!(t.format));
    e.insert("vkFormat".into(), json!(vk));
    e.insert("srgb".into(), json!(t.format.contains("srgb")));
    e.insert(
        "channels".into(),
        json!(match fmt {
            Format::Bc4 | Format::R8 | Format::R16 => 1,
            Format::Bc5 | Format::Rg8 => 2,
            _ => 4,
        }),
    );
    e.insert("gameSize".into(), json!([t.w, t.h]));
    e.insert("gameLevels".into(), json!(t.levels));
    if flat {
        e.insert("flat".into(), json!(true));
    }
    if ktx.is_some() {
        e.insert("size".into(), json!([levels[top].0, levels[top].1]));
        e.insert("levels".into(), json!(levels.len() - top));
        e.insert("ktx2".into(), json!(format!("tex/{}.ktx2", t.id)));
    }
    Ok((e, ktx, webp))
}

/// The part of the extraction after the game is open: everything into `staging`, returns the record.
struct Made {
    index: Map<String, Json>,
    counts: BTreeMap<String, u64>,
    bytes: u64,
    problems: Vec<String>,
}

fn build(
    kfc: &Kfc,
    types: &TypeDb,
    staging: &Path,
    o: &CharacterOptions,
    game: &GameSource,
    p: &mut dyn Progress,
) -> Result<Made> {
    for ty in [
        T_COLLECTION,
        T_BUNDLE,
        T_ITEM,
        T_MODEL,
        T_MATERIAL,
        T_HIERARCHY,
    ] {
        same_layout(types, kfc, ty)?;
    }
    let canceled = |p: &dyn Progress| {
        if p.canceled() {
            Err(Error::new(ErrorCode::Canceled, "Canceled."))
        } else {
            Ok(())
        }
    };
    let g = Game::new(kfc, types);
    let mut problems: Vec<String> = Vec::new();
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();

    // ---- presets, colours, lists, views
    p.report(Some(0.01), "Reading the character creator");
    let coll = g
        .dec
        .decode(T_COLLECTION, &g.one(T_COLLECTION, COLLECTION)?)?;
    let bundle = g.one(T_BUNDLE, UI_BUNDLE)?;
    let ui = g
        .dec
        .decode_path(T_BUNDLE, "characterCustomizationOptions", &bundle)?;
    let views_v = g.dec.decode_path(T_BUNDLE, "characterViews", &bundle)?;

    let mut colors: BTreeMap<String, Map<String, Json>> = BTreeMap::new();
    let mut gradients: BTreeMap<String, [u8; 16]> = BTreeMap::new();
    let mut lists = Map::new();
    let mut add_color = |c: &Value, kind: Option<(&str, usize)>| -> Option<String> {
        let id = hex8(c.get("colorPresetId").u32()?);
        let (mut e, grad) = color_entry(c);
        let entry = colors.entry(id.clone()).or_insert_with(|| {
            e.insert("kinds".into(), json!([]));
            e.insert("number".into(), json!({}));
            e
        });
        if let Some((kind, n)) = kind {
            if let Some(Json::Array(k)) = entry.get_mut("kinds") {
                if !k.iter().any(|x| x == kind) {
                    k.push(json!(kind));
                }
            }
            if let Some(Json::Object(m)) = entry.get_mut("number") {
                m.insert(kind.into(), json!(n));
            }
        }
        if let Some(gg) = grad {
            gradients.entry(id.clone()).or_insert(gg);
        }
        Some(id)
    };
    for (kind, field) in [
        ("skin", "skinColors"),
        ("hair", "hairColors"),
        ("eyes", "eyeColors"),
        ("eyebrows", "eyeBrowColors"),
    ] {
        let ids: Vec<String> = ui
            .get(field)
            .items()
            .iter()
            .enumerate()
            .filter_map(|(i, c)| add_color(c, Some((kind, i + 1))))
            .collect();
        lists.insert(kind.into(), json!(ids));
    }
    for c in coll.get("colors").items() {
        add_color(c, None);
    }
    let style_ids = |field: &str| -> Vec<String> {
        ui.get(field)
            .items()
            .iter()
            .map(|s| id8(&s.get("itemReference").guid().unwrap_or([0; 16])))
            .collect()
    };
    lists.insert("hairstyles".into(), json!(style_ids("hairItems")));
    lists.insert("beards".into(), json!(style_ids("beardItems")));
    lists.insert(
        "voices".into(),
        json!(
            ui.get("voices")
                .items()
                .iter()
                .map(|v| id8(&v.get("voice").guid().unwrap_or([0; 16])))
                .collect::<Vec<_>>()
        ),
    );

    let mut views = Map::new();
    for (name, set) in views_v.fields() {
        let key = match name.as_str() {
            "characterCustomizationPregame" => "pregame".to_string(),
            "characterCustomizationIngame" => "ingame".to_string(),
            other => other.to_string(),
        };
        let vs: Map<String, Json> = set
            .fields()
            .iter()
            .filter_map(|(n, v)| Some((n.clone(), view_entry(v)?)))
            .collect();
        if !vs.is_empty() {
            views.insert(key, Json::Object(vs));
        }
    }
    if !views.contains_key("pregame") {
        problems.push("views: no characterCustomizationPregame cameras".into());
    }

    // presets: the creator's order, then the others
    let by_id: HashMap<u32, &Value> = coll
        .get("presets")
        .items()
        .iter()
        .filter_map(|p| Some((p.get("presetId").u32()?, p)))
        .collect();
    let mut order: Vec<(u32, usize, Option<&Value>)> = Vec::new();
    for (i, tile) in ui.get("presets").items().iter().enumerate() {
        let g = tile.get("presetObject").guid().unwrap_or([0; 16]);
        order.push((id_of(&g), i + 1, Some(tile)));
    }
    let offered: BTreeSet<u32> = order.iter().map(|x| x.0).collect();
    for p in coll.get("presets").items() {
        if let Some(id) = p.get("presetId").u32().filter(|id| !offered.contains(id)) {
            order.push((id, 0, None));
        }
    }
    let mut wanted_items: BTreeSet<[u8; 16]> = BTreeSet::new();
    let mut presets = Vec::new();
    for (id, number, tile) in order {
        let Some(pr) = by_id.get(&id) else {
            problems.push(format!(
                "presets: creator tile {number} names preset {id:08x}, which the collection lacks"
            ));
            continue;
        };
        let refs = pr.get("references");
        let mut parts = Map::new();
        for (part, _) in PARTS {
            if refs.has(part) {
                let g = refs.get(part).guid().unwrap_or([0; 16]);
                // the creator presets' starter clothes are art (owner decision 4: the creator look); an NPC preset's
                // own clothes are not (its VC_ body parts are, as every VC_ item)
                if g != [0; 16] && number > 0 {
                    wanted_items.insert(g);
                }
                parts.insert(part.into(), json!(id8(&g)));
            }
        }
        let cid = |f: &str| hex8(pr.get(f).u32().unwrap_or(0));
        let mut e = Map::new();
        e.insert("id".into(), json!(hex8(id)));
        if let Some(t) = tile {
            e.insert(
                "guid".into(),
                json!(guid_text(&t.get("presetObject").guid().unwrap_or([0; 16]))),
            );
        }
        e.insert("number".into(), json!(number));
        e.insert(
            "gender".into(),
            json!(pr.get("gender").name().unwrap_or("").to_lowercase()),
        );
        e.insert("voice".into(), json!(cid("voicePackId")));
        e.insert("parts".into(), Json::Object(parts));
        e.insert(
            "colors".into(),
            json!({"skin": cid("skinColorPresetId"), "hair": cid("hairColorPresetId"), "beard": cid("beardColorPresetId"),
                   "eyes": cid("eyeColorPresetId"), "eyebrows": cid("eyeBrowColorPresetId")}),
        );
        if let Some(im) = tile.and_then(|t| t.at("previewImage.image").guid_set()) {
            e.insert("previewImage".into(), json!(guid_text(&im)));
        }
        presets.push(Json::Object(e));
    }
    for field in ["hairItems", "beardItems"] {
        for s in ui.get(field).items() {
            if let Some(g) = s.get("itemReference").guid_set() {
                wanted_items.insert(g);
            }
        }
    }
    counts.insert("presets".into(), presets.len() as u64);
    canceled(p)?;

    // ---- items
    p.report(Some(0.03), "Reading the body parts, hairstyles and beards");
    let (name_off, _) = types
        .path(T_ITEM, "debugName")
        .ok_or_else(|| unsupported("keen::ItemInfo.debugName"))?;
    let mut items = Map::new();
    let mut item_names = Map::new();
    let mut models_wanted: BTreeMap<[u8; 16], String> = BTreeMap::new();
    let mut found: BTreeSet<[u8; 16]> = BTreeSet::new();
    let colors_known = types.path(T_ITEM, ITEM_COLORS).is_some();
    if !colors_known {
        problems.push(format!("{T_ITEM}.{ITEM_COLORS} is not in this exe: no item carries its colours (clothing draws untinted)"));
    }
    let mut tinted = 0u64;
    let mut item_keys: Vec<([u8; 16], usize)> =
        g.idx[T_ITEM].iter().map(|(k, v)| (*k, *v)).collect();
    item_keys.sort_by_key(|x| x.1);
    for (guid, ix) in item_keys {
        let raw = kfc.read(ix)?;
        let name = blob_string(&raw, name_off as usize).unwrap_or_default();
        let vc = name.starts_with("VC_") && !name.contains("Dummy");
        if !vc && !wanted_items.contains(&guid) {
            continue;
        }
        let eq = match g.dec.decode_path(T_ITEM, "equipment", &raw) {
            Ok(v) => v,
            Err(e) => {
                problems.push(format!("item {name}: {}", e.message));
                continue;
            }
        };
        found.insert(guid);
        let mut e = Map::new();
        e.insert("guid".into(), json!(guid_text(&guid)));
        e.insert("name".into(), json!(name));
        e.insert("slot".into(), json!(eq.get("slot").name()));
        let vm = eq.get("visualModel").guid_set();
        if let Some(m) = vm {
            models_wanted.entry(m).or_insert_with(|| name.clone());
        }
        e.insert("visualModel".into(), json!(vm.map(|m| id8(&m))));
        let mut vms = Vec::new();
        for x in eq.get("visualModels").items() {
            // an entry without a model is kept: it still wins the game's first-match rule, and the resolver falls back
            // from it (never a blank slot)
            let m = x.get("model").guid_set();
            if let Some(m) = m {
                models_wanted.entry(m).or_insert_with(|| name.clone());
            }
            vms.push(json!({"mask": x.get("mask").flags(), "model": m.map(|m| id8(&m))}));
        }
        e.insert("visualModels".into(), Json::Array(vms));
        e.insert("hideMask".into(), json!(eq.get("hideMask").flags()));
        e.insert(
            "blendShapeMask".into(),
            json!(eq.get("blendShapeMask").flags()),
        );
        let tints = match colors_known.then(|| g.dec.decode_path(T_ITEM, ITEM_COLORS, &raw)) {
            Some(Ok(v)) => item_tints(&v),
            Some(Err(err)) => {
                problems.push(format!("item {name}: {}", err.message));
                None
            }
            None => None,
        };
        if tints.is_some() {
            tinted += 1;
        }
        e.insert("tints".into(), json!(tints));
        let id = id8(&guid);
        item_names.insert(name, json!(id));
        items.insert(id, Json::Object(e));
    }
    for w in wanted_items.difference(&found) {
        problems.push(format!(
            "items: {} (named by a preset or the creator) is not in this game's data",
            guid_text(w)
        ));
    }
    counts.insert("items".into(), items.len() as u64);
    counts.insert("itemTints".into(), tinted);
    canceled(p)?;

    // ---- models (parallel): geo/<id>.bin
    let model_jobs: Vec<([u8; 16], String)> = models_wanted.into_iter().collect();
    p.report(
        Some(0.06),
        &format!(
            "Found {} items and {} models",
            items.len(),
            model_jobs.len()
        ),
    );
    struct ModelDone {
        entry: Map<String, Json>,
        materials: Vec<[u8; 16]>,
        skeleton: Option<[u8; 16]>,
        vertices: usize,
        triangles: usize,
    }
    let done: Mutex<BTreeMap<String, ModelDone>> = Mutex::new(BTreeMap::new());
    let rep = run_parallel(
        &model_jobs,
        o.threads,
        p,
        0.06,
        0.24,
        "Extracting character models",
        |(guid, _)| {
            let v = g
                .get(T_MODEL, guid)?
                .ok_or_else(|| Error::not_found("not in this game's data"))?;
            let ch = content_hash(v.at("renderData.hash"))
                .ok_or_else(|| Error::new(ErrorCode::Parse, "no renderData"))?;
            if ch.size > MAX_RENDER_DATA {
                return Err(unsupported(format!(
                    "render data of {} bytes (at most {MAX_RENDER_DATA})",
                    ch.size
                )));
            }
            let data = kfc.read_content(&ch)?;
            let geo = mesh::geometry(&v, &data, &|g| id8(g))?;
            let id = id8(guid);
            let n = write_file(&staging.join("geo").join(format!("{id}.bin")), &geo.bin)?;
            let mut entry = geo.entry;
            entry.insert("guid".into(), json!(guid_text(guid)));
            entry.insert("file".into(), json!(format!("geo/{id}.bin")));
            entry.insert("bytes".into(), json!(n));
            let mut d = done.lock().unwrap();
            if d.contains_key(&id) {
                return Err(Error::new(
                    ErrorCode::Conflict,
                    format!("model id {id} collides with another model's"),
                ));
            }
            d.insert(
                id,
                ModelDone {
                    entry,
                    materials: geo.materials,
                    skeleton: geo.skeleton,
                    vertices: geo.vertices,
                    triangles: geo.triangles,
                },
            );
            Ok(("geo", n))
        },
        |(guid, item)| format!("model {} (item {item})", guid_text(guid)),
    )?;
    let models = done.into_inner().unwrap();
    if models.is_empty() {
        return Err(Error::new(
            ErrorCode::NotFound,
            "Character art: no character model could be read.",
        )
        .with_detail(rep.failed.iter().take(10).cloned().collect::<Vec<_>>()));
    }
    let mut bytes = rep.bytes;
    counts.insert("geoBytes".into(), rep.bytes);
    problems.extend(rep.failed.iter().cloned());

    // ---- materials
    p.report(Some(0.31), "Reading the materials");
    let mut mat_guids: BTreeSet<[u8; 16]> = BTreeSet::new();
    let mut skel_guids: BTreeSet<[u8; 16]> = BTreeSet::new();
    for m in models.values() {
        mat_guids.extend(m.materials.iter().copied());
        skel_guids.extend(m.skeleton);
    }
    let mut materials: BTreeMap<String, MaterialOut> = BTreeMap::new();
    let mut tex_jobs: BTreeMap<String, TexInfo> = BTreeMap::new();
    for mg in &mat_guids {
        let id = id8(mg);
        let r = g
            .get(T_MATERIAL, mg)
            .and_then(|v| v.ok_or_else(|| Error::not_found("not in this game's data")))
            .and_then(|v| material(&g, mg, &v));
        match r {
            Ok(m) => {
                for t in &m.textures {
                    tex_jobs.entry(t.id.clone()).or_insert_with(|| t.clone());
                }
                materials.insert(id, m);
            }
            Err(e) => problems.push(format!("material {}: {}", guid_text(mg), e.message)),
        }
    }
    canceled(p)?;

    // ---- textures and gradients (parallel)
    enum Job {
        Tex(TexInfo),
        Grad(String, [u8; 16]),
    }
    let mut jobs: Vec<Job> = tex_jobs.into_values().map(Job::Tex).collect();
    if !gradients.is_empty() {
        match same_layout(types, kfc, T_TEXTURE) {
            Ok(_) => jobs.extend(gradients.iter().map(|(c, g)| Job::Grad(c.clone(), *g))),
            Err(e) => problems.push(format!("gradients: {}", e.message)),
        }
    }
    let textures: Mutex<BTreeMap<String, Map<String, Json>>> = Mutex::new(BTreeMap::new());
    let grads: Mutex<BTreeMap<String, Json>> = Mutex::new(BTreeMap::new());
    let sizes: Mutex<BTreeMap<&'static str, (u64, u64)>> = Mutex::new(BTreeMap::new());
    let add = |k: &'static str, n: u64| {
        let mut s = sizes.lock().unwrap();
        let e = s.entry(k).or_default();
        e.0 += 1;
        e.1 += n;
    };
    let rep = run_parallel(
        &jobs,
        o.threads,
        p,
        0.32,
        0.64,
        "Extracting character textures",
        |j| match j {
            Job::Tex(t) => {
                let (mut e, ktx, webp) = texture_files(kfc, t, o)?;
                let mut n = 0;
                if let Some(k) = ktx {
                    let b = write_file(&staging.join("tex").join(format!("{}.ktx2", t.id)), &k)?;
                    add("ktx2", b);
                    e.insert("bytes".into(), json!(b));
                    n += b;
                }
                if let Some((w, size, color)) = webp {
                    let b = write_file(&staging.join("tex").join(format!("{}.webp", t.id)), &w)?;
                    add("webp", b);
                    e.insert(
                        "fallback".into(),
                        json!({"file": format!("tex/{}.webp", t.id), "size": size, "color": color}),
                    );
                    n += b;
                }
                textures.lock().unwrap().insert(t.id.clone(), e);
                Ok(("tex", n))
            }
            Job::Grad(color, guid) => {
                let v = g
                    .get(T_TEXTURE, guid)?
                    .ok_or_else(|| Error::not_found("not in this game's data"))?;
                let name = v.get("format").name().unwrap_or("").to_string();
                let fmt = Format::from_name(&name)
                    .ok_or_else(|| unsupported(format!("gradient format {name}")))?;
                let (w, h) = (
                    v.get("width").u32().unwrap_or(0),
                    v.get("height").u32().unwrap_or(0),
                );
                if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
                    return Err(unsupported(format!("gradient size {w}x{h}")));
                }
                let ch = content_hash(v.at("content.hash"))
                    .ok_or_else(|| Error::new(ErrorCode::Parse, "no content"))?;
                let data = kfc.read_content_prefix(&ch, Some(fmt.level_size(w, h)))?;
                let img = texture::decode(fmt, w, h, &data)?;
                let b = write_file(
                    &staging.join("grad").join(format!("{color}.webp")),
                    &super::image::encode_webp(&img)?,
                )?;
                add("grad", b);
                grads.lock().unwrap().insert(color.clone(), json!({"file": format!("grad/{color}.webp"), "size": [w, h], "srgb": name.contains("srgb")}));
                Ok(("grad", b))
            }
        },
        |j| match j {
            Job::Tex(t) => format!("texture {} ({})", t.id, t.format),
            Job::Grad(c, g) => format!("gradient of colour {c} ({})", guid_text(g)),
        },
    )?;
    bytes += rep.bytes;
    problems.extend(rep.failed.iter().cloned());
    let textures = textures.into_inner().unwrap();
    let grads = grads.into_inner().unwrap();
    for (k, (n, b)) in sizes.into_inner().unwrap() {
        counts.insert(k.to_string(), n);
        counts.insert(format!("{k}Bytes"), b);
    }
    for (id, gj) in &grads {
        if let Some(c) = colors.get_mut(id) {
            c.insert("gradient".into(), gj.clone());
        }
    }

    // ---- skeletons and the still pose
    p.report(Some(0.97), "Reading the skeleton and the creator's pose");
    let mut skels: Vec<Skel> = Vec::new();
    let mut skeletons = Map::new();
    for sg in &skel_guids {
        let id = id8(sg);
        let r = (|| {
            let raw = g
                .raw(T_HIERARCHY, sg)?
                .ok_or_else(|| Error::not_found("not in this game's data"))?;
            let v = g.dec.decode(T_HIERARCHY, &raw)?;
            skeleton(&g, &id, &v, &raw)
        })();
        match r {
            Ok(s) => {
                skeletons.insert(id, skeleton_json(sg, &s));
                skels.push(s);
            }
            Err(e) => problems.push(format!("skeleton {}: {}", guid_text(sg), e.message)),
        }
    }
    let mut poses = Map::new();
    for (key, clip) in [("male", IDLE_MALE), ("female", IDLE_FEMALE)] {
        match pose(&g, clip, &skels) {
            Ok(j) => {
                poses.insert(key.into(), j);
            }
            Err(e) => problems.push(format!("pose {key}: {e}")),
        }
    }

    // ---- the index: only files that were written
    let mut model_index = Map::new();
    let (mut vertices, mut triangles) = (0usize, 0usize);
    for (id, m) in models {
        vertices += m.vertices;
        triangles += m.triangles;
        model_index.insert(id, Json::Object(m.entry));
    }
    let mut material_index = Map::new();
    for (id, mut m) in materials {
        let maps: Map<String, Json> = m
            .maps
            .into_iter()
            .filter(|(_, t)| textures.contains_key(t))
            .map(|(r, t)| (r, json!(t)))
            .collect();
        m.entry.insert("maps".into(), Json::Object(maps));
        material_index.insert(id, Json::Object(m.entry));
    }
    let blend_shapes: Vec<String> = match types.enum_values("keen::BlendShapeFlags") {
        Some(mut v) => {
            v.sort_by_key(|x| x.1);
            let names: Vec<String> = v.into_iter().map(|x| x.0).collect();
            let table: Vec<&str> = mesh::BLEND_SHAPES.iter().map(|x| x.0).collect();
            if names.iter().zip(&table).any(|(a, b)| a != b) {
                problems.push(format!("blend shapes: the game's BlendShapeFlags order differs from Kiln's id table ({names:?})"));
            }
            names
        }
        None => mesh::BLEND_SHAPES.iter().map(|x| x.0.to_string()).collect(),
    };
    let part_slots: Vec<Json> = PARTS.iter().map(|(part, hide)| json!({"part": part, "hide": hide, "mask": slot_mask(part), "shield": SHIELD_PARTS.contains(part)})).collect();
    counts.insert("colors".into(), colors.len() as u64);
    counts.insert("models".into(), model_index.len() as u64);
    counts.insert("materials".into(), material_index.len() as u64);
    counts.insert("skeletons".into(), skeletons.len() as u64);
    counts.insert("poses".into(), poses.len() as u64);
    counts.insert("vertices".into(), vertices as u64);
    counts.insert("triangles".into(), triangles as u64);
    let mut index = Map::new();
    index.insert("format".into(), json!(FORMAT));
    index.insert("recipe".into(), json!(RECIPE));
    index.insert("game".into(), json!({"build": game.build, "kfcVersion": game.kfc_version, "steamBuild": game.steam_build, "unpatched": kfc.is_backup()}));
    index.insert("yawSign".into(), json!(-1));
    index.insert("texCap".into(), json!(o.tex_cap));
    index.insert("fallbackCap".into(), json!(o.fallback_cap));
    index.insert("blendShapes".into(), json!(blend_shapes));
    index.insert("partSlots".into(), Json::Array(part_slots));
    index.insert("views".into(), Json::Object(views));
    index.insert("presets".into(), Json::Array(presets));
    index.insert("lists".into(), Json::Object(lists));
    index.insert(
        "colors".into(),
        Json::Object(
            colors
                .into_iter()
                .map(|(k, v)| (k, Json::Object(v)))
                .collect(),
        ),
    );
    index.insert("items".into(), Json::Object(items));
    index.insert("itemNames".into(), Json::Object(item_names));
    index.insert("models".into(), Json::Object(model_index));
    index.insert("materials".into(), Json::Object(material_index));
    index.insert(
        "textures".into(),
        Json::Object(
            textures
                .into_iter()
                .map(|(k, v)| (k, Json::Object(v)))
                .collect(),
        ),
    );
    index.insert("skeletons".into(), Json::Object(skeletons));
    index.insert("poses".into(), Json::Object(poses));
    index.insert(
        "problems".into(),
        json!(problems.iter().take(200).collect::<Vec<_>>()),
    );
    Ok(Made {
        index,
        counts,
        bytes,
        problems,
    })
}

fn blob_string(b: &[u8], o: usize) -> Option<String> {
    let rel = i32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?) as i64;
    let n = u32::from_le_bytes(b.get(o + 4..o + 8)?.try_into().ok()?) as usize;
    if n == 0 {
        return Some(String::new());
    }
    let start = usize::try_from(o as i64 + rel).ok()?;
    b.get(start..start + n)
        .map(|s| String::from_utf8_lossy(s).into_owned())
}

/// Extracts every character look's art from the client at `game_dir` into `dest` (`<data>/character-assets/`): `geo/`,
/// `tex/`, `grad/`, `index.json`, `.source.json`. Reads the game read-only (through the originals when a mod loader
/// patched the archive); writes into a staging folder and swaps it in at the end, so a canceled or failed run leaves
/// the old art as it was. Needs the game exe's reflection.
pub fn extract_character(
    game_dir: &Path,
    dest: &Path,
    opts: &CharacterOptions,
    steam_build: Option<String>,
    p: &mut dyn Progress,
) -> Result<SourceInfo> {
    let t0 = std::time::Instant::now();
    refuse_inside_game(dest, game_dir)?;
    p.report(Some(0.0), "Reading the game's data");
    let kfc = Kfc::open_unpatched(&super::client_kfc(game_dir)?)?;
    let exe = game_dir.join("enshrouded.exe");
    let raw = std::fs::read(&exe).map_err(|e| {
        unsupported(format!(
            "the game's exe could not be read ({}: {e})",
            exe.display()
        ))
    })?;
    let sha = shroudforge_loader_config::savegame_sets::hash(&raw);
    let types = TypeDb::from_exe(&exe)
        .map_err(|e| unsupported(format!("the game's exe: {}", e.message)))?;
    let game = GameSource {
        path: game_dir.display().to_string(),
        build: super::build_of(&kfc.version),
        kfc_version: kfc.version.clone(),
        steam_build,
        exe_sha256: Some(sha),
        layouts: Some(super::LayoutSource::Reflection),
    };
    extract_from(&kfc, &types, game, dest, opts, t0, p)
}

/// [`extract_character`] with the archive and reflection already open (tests use synthetic ones).
pub fn extract_from(
    kfc: &Kfc,
    types: &TypeDb,
    game: GameSource,
    dest: &Path,
    opts: &CharacterOptions,
    t0: std::time::Instant,
    p: &mut dyn Progress,
) -> Result<SourceInfo> {
    if p.canceled() {
        return Err(Error::new(ErrorCode::Canceled, "Canceled."));
    }
    std::fs::create_dir_all(dest).map_err(crate::art::support::io_at(dest, "creating"))?;
    clean_leftovers(dest);
    let staging = dest.join(format!(
        ".extract-{}-{:x}",
        std::process::id(),
        crate::art::support::now_unix()
    ));
    let result = (|| {
        for d in DIRS {
            std::fs::create_dir_all(staging.join(d))
                .map_err(crate::art::support::io_at(&staging, "creating"))?;
        }
        let made = build(kfc, types, &staging, opts, &game, p)?;
        if p.canceled() {
            return Err(Error::new(ErrorCode::Canceled, "Canceled."));
        }
        p.report(Some(0.99), "Putting the character art in place");
        let idx_path = staging.join(INDEX);
        crate::art::support::write_json_atomic(&idx_path, &Json::Object(made.index))?;
        let idx_bytes = std::fs::metadata(&idx_path)
            .map_err(crate::art::support::io_at(&idx_path, "reading"))?
            .len();
        let mut problems = made.problems;
        problems.truncate(50);
        let info = SourceInfo {
            format: 1,
            kind: "character".into(),
            source: "game".into(),
            recipe: Some(RECIPE),
            game: Some(game.clone()),
            from: None,
            counts: made.counts,
            skipped: Default::default(),
            bytes: made.bytes + idx_bytes,
            extracted: crate::art::support::now_rfc3339(),
            seconds: Some((t0.elapsed().as_secs_f64() * 10.0).round() / 10.0),
            tool: Some(format!(
                "kiln-manage {} gameart character",
                env!("CARGO_PKG_VERSION")
            )),
            problems,
        };
        write_source(&staging, &info)?;
        let mut paths = DIRS.to_vec();
        paths.extend([INDEX, super::SOURCE_FILE]);
        swap_in(&staging, dest, &paths)?;
        Ok(info)
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}
