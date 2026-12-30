//! `keen::RenderModel` LOD 0 → one geometry file (a port of the decode in Kiln's MIT `tools/kfc/kfc/mesh.py`; format:
//! docs/re/models.md sections 3 and 5). The model's `renderData` content blob holds every GPU buffer, addressed by the
//! `Range32` fields `{start, count}` (bytes): vertexData, skinningData, blendShapeData, indexData. A vertex group (the
//! meshes sharing `vertexDataByteOffset`) has one stream per attribute, `vertexCount` elements each:
//!
//! | stream | bytes | encoding |
//! |---|---|---|
//! | position | 8 | x21y21z21 unorm in the model's quantization box (`lo`, `hi` u32: x = lo >> 11, y = (lo & 0x7FF) << 10 \| (hi >> 21) & 0x3FF, z = hi & 0x1FFFFF); quantization `none`: 4 x f16 |
//! | normal, tangent | 4 | 10:10:10:2 snorm (w = handedness on tangents) |
//! | colour | 4 | RGBA8 unorm |
//! | texcoord | 4 | 2 x f16 |
//!
//! Skinning: 8 bytes per vertex from `skinVertexOffset` (4 x u8 model joints through `skinningMap`, 4 x u8 weights).
//! Blend shapes: per data-holding group, every vertex of shape 0, then of shape 1, ..., 3 x f16 each. Indices: u16, local
//! to the group. Everything is written right-handed (x mirrored, tangent w negated; FORMAT.md section 2).

use crate::art::blob::Value;
use crate::art::kfc::guid_text;
use crate::art::{Error, ErrorCode, Result};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const Q21: f32 = ((1u32 << 21) - 1) as f32;

/// keen::BlendShapeFlags (bit i of a BlendShapeMask) → the BlendShapeId a model lists: the client's fixed table (client
/// 0x14152a898, tools/kfc mesh.py `BLEND_SHAPES`).
pub const BLEND_SHAPES: [(&str, &str); 26] = [
    ("Female", "3ec83c3b-82b6-4731-a7b9-4463f9b5c76d"),
    ("Hat", "fc7fc617-3863-4b8d-ae43-082152713256"),
    ("Hood", "2b3fc521-07c4-440d-be70-307bc0b35898"),
    ("Jaw01", "43fde1e6-0196-4ba9-97db-beeea2e26e56"),
    ("Jaw02", "552be9b4-f21a-46d2-af20-3e8a401d6ab4"),
    ("Jaw03", "5ad93866-5d4a-4acf-b6bb-7d921d19c775"),
    ("Jaw04", "531aeae7-0dbf-4038-93f9-dba2ec60adbc"),
    ("Jaw05", "0ccc503e-0583-4444-99ea-57c11be270ee"),
    ("Jaw06", "b41d570e-dc19-44a7-9672-11bef496d2fe"),
    ("Jaw07", "17237349-2a2e-4660-b080-ed5fad00068d"),
    ("Jaw08", "ba84be17-0280-4f45-bbb1-6fdd0a730420"),
    ("Jaw09", "880334c2-bef9-4ccd-84d1-66b0ebdc502b"),
    ("Jaw10", "b5b9ec46-176a-4668-80e8-1671c1adfebd"),
    ("Jaw11", "36753a8b-3409-4948-a779-cbb94da8dcc0"),
    ("Jaw12", "c9ec3a54-b035-4bed-9126-967415d7509d"),
    ("Jaw13", "55880850-79de-4c24-91c3-fdb4b42f34d9"),
    ("Jaw14", "b6473d9c-a42a-4cdb-999c-3bd080c2d4ee"),
    ("Jaw15", "7a97c809-9a26-449e-9297-724d4d7a4db2"),
    ("Jaw16", "d1d46eec-5da9-4899-b6f9-2e617e0ec670"),
    ("NoArmor", "c14fbcd5-1577-493e-a348-b0da20b83d6c"),
    ("Shield", "5a272f2b-5397-48aa-8543-cb3f4968c1a8"),
    ("Tight", "09ea4cf7-5e1b-4335-9689-f4dbb61dc199"),
    ("ArmsTight01", "7b972fea-d31c-4833-ae90-a0eb2bcefe71"),
    ("LegsBeltTight", "199337da-538e-42db-bac1-34106dcc39e8"),
    ("LegsFeetTight", "4abf7c82-2c16-4757-9fe4-b5e7f6b158a6"),
    ("LegsFeetTight01", "178e21c0-3b72-4c50-ae2e-a59ade68555e"),
];

/// A blend shape's name from its id (the GUID text when the table has no name for it).
pub fn shape_name(g: &[u8; 16]) -> String {
    let t = guid_text(g);
    BLEND_SHAPES
        .iter()
        .find(|(_, id)| *id == t)
        .map_or(t, |(n, _)| n.to_string())
}

/// IEEE half → f32.
pub fn f16(h: u16) -> f32 {
    let s = if h >> 15 == 1 { -1.0 } else { 1.0 };
    let e = (h >> 10 & 0x1f) as i32;
    let m = (h & 0x3ff) as f32;
    s * match e {
        0 => m * 2f32.powi(-24),
        31 => {
            if m == 0.0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => (1.0 + m / 1024.0) * 2f32.powi(e - 15),
    }
}

fn sn10(v: u32) -> f32 {
    let v = (v & 0x3ff) as i32;
    let v = if v >= 512 { v - 1024 } else { v };
    (v as f32 / 511.0).max(-1.0)
}

/// 10:10:10:2 snorm → (x, y, z, w).
pub fn unpack_1010102(u: u32) -> [f32; 4] {
    let w = (u >> 30 & 3) as i32;
    let w = if w >= 2 { w - 4 } else { w };
    [sn10(u), sn10(u >> 10), sn10(u >> 20), w as f32]
}

/// x21y21z21 unorm → the 21-bit integers.
pub fn unpack_pos21(lo: u32, hi: u32) -> [u32; 3] {
    [
        lo >> 11,
        ((lo & 0x7ff) << 10) | ((hi >> 21) & 0x3ff),
        hi & 0x1f_ffff,
    ]
}

fn bad(model: &str, what: impl std::fmt::Display) -> Error {
    Error::new(ErrorCode::Parse, format!("model {model}: {what}"))
}

/// One stream of the geometry file.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub offset: usize,
    pub count: usize,
    pub ty: &'static str,
    pub size: usize,
    pub normalized: bool,
}

impl Stream {
    pub fn json(&self) -> Json {
        json!({"offset": self.offset, "count": self.count, "type": self.ty, "size": self.size, "normalized": self.normalized})
    }
}

/// The streams back to back, each on a 4-byte boundary.
#[derive(Default)]
pub struct Bin {
    pub bytes: Vec<u8>,
}

impl Bin {
    fn start(&mut self) -> usize {
        while self.bytes.len() % 4 != 0 {
            self.bytes.push(0);
        }
        self.bytes.len()
    }
    pub fn f32s(&mut self, v: &[f32], size: usize) -> Stream {
        let offset = self.start();
        v.iter()
            .for_each(|x| self.bytes.extend_from_slice(&x.to_le_bytes()));
        Stream {
            offset,
            count: v.len() / size,
            ty: "f32",
            size,
            normalized: false,
        }
    }
    pub fn u16s(&mut self, v: &[u16], size: usize) -> Stream {
        let offset = self.start();
        v.iter()
            .for_each(|x| self.bytes.extend_from_slice(&x.to_le_bytes()));
        Stream {
            offset,
            count: v.len() / size,
            ty: "u16",
            size,
            normalized: false,
        }
    }
    /// Half floats as their bits: the game's own (copied, or with the sign flipped), so nothing is lost.
    pub fn f16s(&mut self, v: &[u16], size: usize) -> Stream {
        let offset = self.start();
        v.iter()
            .for_each(|x| self.bytes.extend_from_slice(&x.to_le_bytes()));
        Stream {
            offset,
            count: v.len() / size,
            ty: "f16",
            size,
            normalized: false,
        }
    }
    /// Unit values (normals, tangents) as normalized i16: round(x * 32767), steps of 1/32767, far finer than the
    /// game's 10 bits per component.
    pub fn snorm16s(&mut self, v: &[f32], size: usize) -> Stream {
        let offset = self.start();
        v.iter().for_each(|x| {
            self.bytes
                .extend_from_slice(&((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes())
        });
        Stream {
            offset,
            count: v.len() / size,
            ty: "i16",
            size,
            normalized: true,
        }
    }
    pub fn u8s(&mut self, v: &[u8], size: usize, normalized: bool) -> Stream {
        let offset = self.start();
        self.bytes.extend_from_slice(v);
        Stream {
            offset,
            count: v.len() / size,
            ty: "u8",
            size,
            normalized,
        }
    }
}

/// A Range32 field `{start, count}`.
fn range(d: &Value, name: &str) -> (usize, usize) {
    let r = d.get(name);
    (
        r.get("start").usize().unwrap_or(0),
        r.get("count").usize().unwrap_or(0),
    )
}

/// The vertex groups that hold blend shape data, by `vertexDataByteOffset` (mesh.py `blend_groups`): a group's
/// `blendShapeByteOffset` is its start inside blendShapeData, and a group with no data also says 0, so the range's
/// size tells which of the groups at 0 owns it.
fn blend_groups(meshes: &[Value], shapes: usize, total: usize) -> BTreeSet<usize> {
    if shapes == 0 || total == 0 {
        return BTreeSet::new();
    }
    let mut groups: BTreeMap<usize, &Value> = BTreeMap::new();
    for m in meshes {
        groups
            .entry(m.get("vertexDataByteOffset").usize().unwrap_or(0))
            .or_insert(m);
    }
    let vc = |g: &Value| g.get("vertexCount").usize().unwrap_or(0);
    let bso = |g: &Value| g.get("blendShapeByteOffset").usize().unwrap_or(0);
    let others: usize = groups
        .values()
        .filter(|g| bso(g) != 0)
        .map(|g| vc(g) * 6 * shapes)
        .sum();
    let rest = total.saturating_sub(others);
    let mut out: BTreeSet<usize> = groups
        .iter()
        .filter(|(_, g)| bso(g) != 0)
        .map(|(o, _)| *o)
        .collect();
    if let Some((o, _)) = groups
        .iter()
        .find(|(_, g)| bso(g) == 0 && vc(g) * 6 * shapes == rest)
    {
        out.insert(*o);
    }
    out
}

/// A model's LOD 0 as a geometry file and its index entry (without `file`/`bytes`, which the caller adds).
pub struct Geometry {
    pub bin: Vec<u8>,
    pub entry: Map<String, Json>,
    /// Material GUIDs of the submeshes (index entry `submeshes[].material` holds their ids).
    pub materials: Vec<[u8; 16]>,
    pub skeleton: Option<[u8; 16]>,
    pub vertices: usize,
    pub triangles: usize,
}

/// Decodes LOD 0 of a decoded `keen::RenderModel` `d` with its `renderData` blob `data`. `id8` makes the 8-digit id of a GUID.
pub fn geometry(d: &Value, data: &[u8], id8: &dyn Fn(&[u8; 16]) -> String) -> Result<Geometry> {
    let name = d.get("debugName").str().unwrap_or("").to_string();
    let meshes = d.get("meshes").items();
    let lods = d.get("lods").items();
    let sel: &[Value] = match lods.first() {
        Some(l) => {
            let (o, n) = (
                l.get("meshOffset").usize().unwrap_or(0),
                l.get("meshCount").usize().unwrap_or(0),
            );
            meshes
                .get(o..o + n)
                .ok_or_else(|| bad(&name, "LOD 0 names meshes the model does not have"))?
        }
        None => meshes,
    };
    if sel.is_empty() {
        return Err(bad(&name, "no meshes"));
    }
    let vec3 = |f: &str| d.get(f).vec3().ok_or_else(|| bad(&name, format!("no {f}")));
    let (scale, offset) = (vec3("positionScale")?, vec3("positionOffset")?);
    let (vstart, _) = range(d, "vertexData");
    let (sstart, scount) = range(d, "skinningData");
    let (bstart, btotal) = range(d, "blendShapeData");
    let (istart, _) = range(d, "indexData");
    let smap: Vec<u16> = d
        .get("skinningMap")
        .items()
        .iter()
        .map(|v| v.u64().unwrap_or(0) as u16)
        .collect();
    let shape_ids: Vec<[u8; 16]> = d
        .get("blendShapes")
        .items()
        .iter()
        .map(|b| b.get("id").guid().unwrap_or([0; 16]))
        .collect();
    let shape_names: Vec<String> = shape_ids.iter().map(shape_name).collect();
    let blend_at = blend_groups(meshes, shape_ids.len(), btotal);
    let mats = d.get("materials").items();
    let slice = |o: usize, n: usize, what: &str| -> Result<&[u8]> {
        o.checked_add(n)
            .and_then(|e| data.get(o..e))
            .ok_or_else(|| {
                bad(
                    &name,
                    format!("{what} outside renderData ({} B)", data.len()),
                )
            })
    };

    let mut bin = Bin::default();
    let mut groups: Vec<Json> = Vec::new();
    let mut group_of: HashMap<usize, (usize, usize)> = HashMap::new(); // vertexDataByteOffset -> (group index, vertexCount)
    let mut submeshes = Vec::new();
    let mut materials = Vec::new();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut triangles = 0;
    let mut vertices = 0;
    for m in sel {
        let vdo = m.get("vertexDataByteOffset").usize().unwrap_or(0);
        let n = m
            .get("vertexCount")
            .usize()
            .ok_or_else(|| bad(&name, "mesh without vertexCount"))?;
        let gi = match group_of.get(&vdo) {
            Some(&(gi, gn)) => {
                if gn != n {
                    return Err(bad(
                        &name,
                        "two meshes of one vertex group differ in vertexCount",
                    ));
                }
                gi
            }
            None => {
                let fmt = m.get("vertexFormat").name().unwrap_or("").to_string();
                let streams: &[(&str, usize)] = match fmt.as_str() {
                    "P" => &[("position", 8)],
                    "PC" => &[("position", 8), ("color", 4)],
                    "PCT" => &[("position", 8), ("color", 4), ("texcoord", 4)],
                    "PNT" => &[("position", 8), ("normal", 4), ("texcoord", 4)],
                    "PNTCT" => &[
                        ("position", 8),
                        ("normal", 4),
                        ("tangent", 4),
                        ("color", 4),
                        ("texcoord", 4),
                    ],
                    _ => {
                        return Err(Error::new(
                            ErrorCode::Unsupported,
                            format!("model {name}: vertex format {fmt:?}"),
                        ));
                    }
                };
                let quant21 = m.get("positionQuantization").name() == Some("x21y21z21_unorm");
                let stride = m.get("vertexStride").usize().unwrap_or(0);
                if streams.iter().map(|s| s.1).sum::<usize>() != stride {
                    return Err(bad(&name, format!("{fmt} with stride {stride}")));
                }
                let mut o = vstart + vdo;
                let mut js = Map::new();
                for &(attr, size) in streams {
                    let b = slice(o, n * size, attr)?;
                    o += n * size;
                    let u32s = || {
                        b.chunks_exact(4)
                            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
                    };
                    let h16 = |c: &[u8]| f16(u16::from_le_bytes([c[0], c[1]]));
                    match attr {
                        "position" => {
                            let mut p = Vec::with_capacity(3 * n);
                            for c in b.chunks_exact(8) {
                                let v = if quant21 {
                                    let q = unpack_pos21(
                                        u32::from_le_bytes(c[0..4].try_into().unwrap()),
                                        u32::from_le_bytes(c[4..8].try_into().unwrap()),
                                    );
                                    [0, 1, 2].map(|i| offset[i] + q[i] as f32 / Q21 * scale[i])
                                } else {
                                    [h16(&c[0..2]), h16(&c[2..4]), h16(&c[4..6])]
                                };
                                let v = [-v[0], v[1], v[2]];
                                for i in 0..3 {
                                    lo[i] = lo[i].min(v[i]);
                                    hi[i] = hi[i].max(v[i]);
                                }
                                p.extend_from_slice(&v);
                            }
                            js.insert("position".into(), bin.f32s(&p, 3).json());
                        }
                        "normal" => {
                            let v: Vec<f32> = u32s()
                                .flat_map(|u| {
                                    let n = unpack_1010102(u);
                                    let l =
                                        (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
                                    [-n[0] / l, n[1] / l, n[2] / l]
                                })
                                .collect();
                            js.insert("normal".into(), bin.snorm16s(&v, 3).json());
                        }
                        "tangent" => {
                            let v: Vec<f32> = u32s()
                                .flat_map(|u| {
                                    let t = unpack_1010102(u);
                                    let l =
                                        (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt().max(1e-6);
                                    [
                                        -t[0] / l,
                                        t[1] / l,
                                        t[2] / l,
                                        if t[3] < 0.0 { 1.0 } else { -1.0 },
                                    ]
                                })
                                .collect();
                            js.insert("tangent".into(), bin.snorm16s(&v, 4).json());
                        }
                        "color" => {
                            js.insert("color".into(), bin.u8s(b, 4, true).json());
                        }
                        _ => {
                            let v: Vec<u16> = b
                                .chunks_exact(2)
                                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                                .collect();
                            js.insert("uv".into(), bin.f16s(&v, 2).json());
                        }
                    }
                }
                if scount > 0 {
                    let svo = m.get("skinVertexOffset").usize().unwrap_or(0);
                    let b = slice(sstart + 8 * svo, 8 * n, "skinningData")?;
                    let mut joints = Vec::with_capacity(4 * n);
                    let mut weights = Vec::with_capacity(4 * n);
                    for c in b.chunks_exact(8) {
                        joints.extend(
                            c[..4]
                                .iter()
                                .map(|&i| smap.get(i as usize).copied().unwrap_or(0)),
                        );
                        weights.extend_from_slice(&c[4..8]);
                    }
                    // the player skeleton has 104 joints: one byte each (u16 for a skeleton past 256)
                    let small: Option<Vec<u8>> =
                        joints.iter().map(|&j| u8::try_from(j).ok()).collect();
                    let js_joints = match small {
                        Some(j) => bin.u8s(&j, 4, false),
                        None => bin.u16s(&joints, 4),
                    };
                    js.insert("joints".into(), js_joints.json());
                    js.insert("weights".into(), bin.u8s(&weights, 4, true).json());
                }
                let mut morphs = Map::new();
                if blend_at.contains(&vdo) {
                    let bso = m.get("blendShapeByteOffset").usize().unwrap_or(0);
                    for (si, sn) in shape_names.iter().enumerate() {
                        let b = slice(bstart + bso + si * n * 6, n * 6, "blendShapeData")?;
                        // the game's half floats, x mirrored by its sign bit
                        let v: Vec<u16> = b
                            .chunks_exact(6)
                            .flat_map(|c| {
                                let h = |i: usize| u16::from_le_bytes([c[i], c[i + 1]]);
                                [h(0) ^ 0x8000, h(2), h(4)]
                            })
                            .collect();
                        morphs.insert(sn.clone(), bin.f16s(&v, 3).json());
                    }
                }
                vertices += n;
                groups.push(json!({"vertexCount": n, "streams": js, "morphs": morphs}));
                group_of.insert(vdo, (groups.len() - 1, n));
                groups.len() - 1
            }
        };
        let ic = m.get("indexCount").usize().unwrap_or(0);
        let io = m.get("indexOffset").usize().unwrap_or(0);
        let b = slice(istart + 2 * io, 2 * ic, "indexData")?;
        let idx: Vec<u16> = b
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        if idx.iter().any(|&i| i as usize >= n) {
            return Err(bad(&name, "an index past its vertex group"));
        }
        triangles += ic / 3;
        let mi = m.get("materialIndex").usize().unwrap_or(0);
        let mat = mats
            .get(mi)
            .ok_or_else(|| bad(&name, format!("material index {mi}")))?;
        let mg = mat
            .get("material")
            .guid()
            .ok_or_else(|| bad(&name, "material without a reference"))?;
        materials.push(mg);
        let mut sm = Map::new();
        sm.insert("group".into(), json!(gi));
        sm.insert("material".into(), json!(id8(&mg)));
        sm.insert("index".into(), bin.u16s(&idx, 1).json());
        if let Some(e) = mat.get("renderEffectId").name() {
            sm.insert("effect".into(), json!(e));
        }
        if mat.has("materialFlags") {
            sm.insert("flags".into(), json!(mat.get("materialFlags").flags()));
        }
        submeshes.push(Json::Object(sm));
    }
    let skeleton = d.get("hierarchy").guid_set();
    let mut e = Map::new();
    e.insert("name".into(), json!(name));
    e.insert(
        "skeleton".into(),
        skeleton.as_ref().map_or(Json::Null, |g| json!(id8(g))),
    );
    e.insert("bounds".into(), json!({"min": lo, "max": hi}));
    e.insert("blendShapes".into(), json!(shape_names));
    e.insert("groups".into(), Json::Array(groups));
    e.insert("submeshes".into(), Json::Array(submeshes));
    Ok(Geometry {
        bin: bin.bytes,
        entry: e,
        materials,
        skeleton,
        vertices,
        triangles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codecs() {
        assert_eq!(f16(0x3c00), 1.0);
        assert_eq!(f16(0xc000), -2.0);
        assert_eq!(f16(0x3800), 0.5);
        assert_eq!(f16(0), 0.0);
        assert!((f16(0x0001) - 5.960_464_5e-8).abs() < 1e-12, "subnormal");
        // x = 511 (+1), y = -511 (-1), z = 0, w = 01
        let u = 511 | (((-511i32) as u32 & 0x3ff) << 10) | (1 << 30);
        assert_eq!(unpack_1010102(u), [1.0, -1.0, 0.0, 1.0]);
        assert_eq!(unpack_1010102(3 << 30)[3], -1.0);
        // the 21-bit split
        let (x, y, z) = (0x1f_ffffu32, 0x12345u32, 7u32);
        let lo = (x << 11) | (y >> 10);
        let hi = z | ((y & 0x3ff) << 21);
        assert_eq!(unpack_pos21(lo, hi), [x, y, z]);
        assert_eq!(shape_name(&[0; 16]), "00000000-0000-0000-0000-000000000000");
    }
}
