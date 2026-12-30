//! Decodes a reflected resource (a "blob": the struct, then its out-of-line data) into [`Value`]s by the exe's own
//! reflection, so fields are read by name (a port of Kiln's MIT `tools/kfc/kfc/blob.py`). Out-of-line kinds hold a
//! signed 32-bit offset relative to the position of that offset field itself:
//!
//! | kind | bytes |
//! |---|---|
//! | blob array | `{i32 rel, u32 count}`: elements of the inner type, contiguous |
//! | blob string | `{i32 rel, u32 length}`: UTF-8, not NUL-terminated |
//! | blob optional | `{i32 rel}`: 0 = empty, else one inner value |
//! | blob variant | `{u32 type hash, i32 rel (from +4), u32 size}`: a value of the derived type, hash 0 = empty |
//!
//! Object references and GUIDs are 16 bytes (`keen::Guid` memory order). A bitmask's value is a set of bit indices
//! named by its inner flag enum. Every read is bounds-checked: data that does not fit its type is an error, never a
//! guess.

use super::kfc::{fnv1a32, guid_text};
use super::refl::*;
use crate::art::{Error, ErrorCode, Result};

/// A decoded value. Structs keep their field order (base fields first).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    Str(String),
    Guid([u8; 16]),
    /// An enum value: its name ("" when the enum has none for it) and number.
    Enum(String, u64),
    /// A bitmask: the names of its set bits (`#<bit>` for unnamed ones) and the raw bits.
    Flags(Vec<String>, u64),
    Struct(Vec<(String, Value)>),
    Array(Vec<Value>),
    /// A blob array of bytes.
    Bytes(Vec<u8>),
    /// A blob variant: the derived type's name and its value.
    Variant(String, Box<Value>),
    /// A kind this decoder does not read (ds_* containers).
    Raw(u8),
}

static NULL: Value = Value::Null;

impl Value {
    /// A struct's field (Null when absent or not a struct).
    pub fn get(&self, name: &str) -> &Value {
        match self {
            Value::Struct(f) => f.iter().find(|(n, _)| n == name).map_or(&NULL, |(_, v)| v),
            _ => &NULL,
        }
    }
    /// A dotted path of fields (`previewImage.image`).
    pub fn at(&self, path: &str) -> &Value {
        path.split('.').fold(self, |v, seg| v.get(seg))
    }
    pub fn has(&self, name: &str) -> bool {
        matches!(self, Value::Struct(f) if f.iter().any(|(n, _)| n == name))
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
    pub fn f64(&self) -> Option<f64> {
        match self {
            Value::Float(x) => Some(*x),
            Value::Int(x) => Some(*x as f64),
            Value::UInt(x) => Some(*x as f64),
            _ => None,
        }
    }
    pub fn f32(&self) -> Option<f32> {
        self.f64().map(|x| x as f32)
    }
    /// An unsigned number: a plain integer, an enum's number, a bitmask's bits, or a `{value}` wrapper struct (the
    /// game's id types: `CharacterPresetId { value }`).
    pub fn u64(&self) -> Option<u64> {
        match self {
            Value::UInt(x) => Some(*x),
            Value::Int(x) => u64::try_from(*x).ok(),
            Value::Bool(b) => Some(*b as u64),
            Value::Enum(_, x) | Value::Flags(_, x) => Some(*x),
            Value::Struct(f) if f.len() == 1 && f[0].0 == "value" => f[0].1.u64(),
            _ => None,
        }
    }
    pub fn u32(&self) -> Option<u32> {
        self.u64().and_then(|x| u32::try_from(x).ok())
    }
    pub fn usize(&self) -> Option<usize> {
        self.u64().and_then(|x| usize::try_from(x).ok())
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    /// An enum's name.
    pub fn name(&self) -> Option<&str> {
        match self {
            Value::Enum(n, _) if !n.is_empty() => Some(n),
            _ => None,
        }
    }
    pub fn guid(&self) -> Option<[u8; 16]> {
        match self {
            Value::Guid(g) => Some(*g),
            _ => None,
        }
    }
    /// A GUID that is not all zeros.
    pub fn guid_set(&self) -> Option<[u8; 16]> {
        self.guid().filter(|g| g.iter().any(|&b| b != 0))
    }
    pub fn flags(&self) -> Vec<String> {
        match self {
            Value::Flags(n, _) => n.clone(),
            _ => Vec::new(),
        }
    }
    pub fn items(&self) -> &[Value] {
        match self {
            Value::Array(v) => v,
            _ => &[],
        }
    }
    pub fn fields(&self) -> &[(String, Value)] {
        match self {
            Value::Struct(f) => f,
            _ => &[],
        }
    }
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Bytes(b) => Some(b),
            _ => None,
        }
    }
    /// `{x, y, z}` (Vector3, float3).
    pub fn vec3(&self) -> Option<[f32; 3]> {
        Some([
            self.get("x").f32()?,
            self.get("y").f32()?,
            self.get("z").f32()?,
        ])
    }

    /// The value as JSON: numbers, strings, names, GUID text, arrays and objects (raw kinds as null).
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Value::Null | Value::Raw(_) => serde_json::Value::Null,
            Value::Bool(b) => json!(b),
            Value::Int(x) => json!(x),
            Value::UInt(x) => json!(x),
            Value::Float(x) => json!(x),
            Value::Str(s) => json!(s),
            Value::Guid(g) => json!(guid_text(g)),
            Value::Enum(n, x) => {
                if n.is_empty() {
                    json!(x)
                } else {
                    json!(n)
                }
            }
            Value::Flags(n, _) => json!(n),
            Value::Struct(f) => {
                serde_json::Value::Object(f.iter().map(|(k, v)| (k.clone(), v.to_json())).collect())
            }
            Value::Array(v) => serde_json::Value::Array(v.iter().map(Value::to_json).collect()),
            Value::Bytes(b) => json!(b),
            Value::Variant(n, v) => json!({"$type": n, "value": v.to_json()}),
        }
    }
}

fn err(what: impl Into<String>) -> Error {
    Error::new(ErrorCode::Parse, what.into())
}

/// How many values one decode may make of a blob of `b` bytes. Every value takes at least one byte of its own except a
/// struct, a typedef or an array and the first thing inside it (a few levels at one offset), so real data stays far
/// below this; out-of-line offsets that point at the same bytes again and again (an archive built to blow up the
/// decoder) stop here instead of growing without bound.
fn budget(b: &[u8]) -> usize {
    b.len().saturating_mul(8).saturating_add(1 << 16)
}

/// Reads values of reflected types out of resource bytes.
pub struct Decoder<'a> {
    pub types: &'a TypeDb,
    pub max_array: usize,
}

impl<'a> Decoder<'a> {
    pub fn new(types: &'a TypeDb) -> Decoder<'a> {
        Decoder {
            types,
            max_array: 1 << 22,
        }
    }

    /// The whole resource of type `ty`.
    pub fn decode(&self, ty: &str, b: &[u8]) -> Result<Value> {
        let t = self
            .types
            .get(ty)
            .ok_or_else(|| Error::new(ErrorCode::Unsupported, format!("no reflection for {ty}")))?;
        self.value(t, b, 0, 0, &mut budget(b))
    }

    /// One field path of a resource of type `ty` (`characterCustomizationOptions`), without decoding the rest.
    pub fn decode_path(&self, ty: &str, path: &str, b: &[u8]) -> Result<Value> {
        let (off, ft) = self
            .types
            .path(ty, path)
            .ok_or_else(|| Error::new(ErrorCode::Unsupported, format!("no field {ty}.{path}")))?;
        let ft = ft.ok_or_else(|| {
            Error::new(
                ErrorCode::Unsupported,
                format!("{ty}.{path}: type not reflected"),
            )
        })?;
        self.value(ft, b, off as usize, 0, &mut budget(b))
    }

    pub fn value_of(&self, t: &TypeRec, b: &[u8], o: usize) -> Result<Value> {
        self.value(t, b, o, 0, &mut budget(b))
    }

    fn inner(&self, t: &TypeRec) -> Option<&'a TypeRec> {
        t.inner.as_deref().and_then(|n| self.types.get(n))
    }

    fn bytes<'b>(b: &'b [u8], o: usize, n: usize, what: &str) -> Result<&'b [u8]> {
        o.checked_add(n).and_then(|e| b.get(o..e)).ok_or_else(|| {
            err(format!(
                "{what} at {o:#x}+{n} outside the blob ({} B)",
                b.len()
            ))
        })
    }

    fn rel(b: &[u8], o: usize, at: usize, what: &str) -> Result<usize> {
        let r = i32::from_le_bytes(Self::bytes(b, o, 4, what)?.try_into().unwrap()) as i64;
        usize::try_from(at as i64 + r)
            .map_err(|_| err(format!("{what} at {o:#x}: offset before the blob")))
    }

    fn uint(b: &[u8], o: usize, size: u32, what: &str) -> Result<u64> {
        let s = Self::bytes(b, o, size as usize, what)?;
        Ok(match size {
            1 => s[0] as u64,
            2 => u16::from_le_bytes([s[0], s[1]]) as u64,
            4 => u32::from_le_bytes(s.try_into().unwrap()) as u64,
            8 => u64::from_le_bytes(s.try_into().unwrap()),
            _ => return Err(err(format!("{what}: integer of {size} bytes"))),
        })
    }

    fn value(
        &self,
        t: &TypeRec,
        b: &[u8],
        o: usize,
        depth: usize,
        left: &mut usize,
    ) -> Result<Value> {
        if depth > 64 {
            return Err(err(format!("{}: nesting too deep", t.name)));
        }
        if *left == 0 {
            return Err(err(format!(
                "{}: more values than the blob holds (out-of-line data read over and over)",
                t.name
            )));
        }
        *left -= 1;
        let name = t.name.as_str();
        Ok(match t.kind {
            K_BOOL => Value::Bool(Self::bytes(b, o, 1, name)?[0] != 0),
            K_U8 | K_U16 | K_U32 | K_U64 => {
                let size = match t.kind {
                    K_U8 => 1,
                    K_U16 => 2,
                    K_U32 => 4,
                    _ => 8,
                };
                Value::UInt(Self::uint(b, o, size, name)?)
            }
            K_S8 | K_S16 | K_S32 | K_S64 => {
                let size = match t.kind {
                    K_S8 => 1,
                    K_S16 => 2,
                    K_S32 => 4,
                    _ => 8,
                };
                let v = Self::uint(b, o, size, name)?;
                let shift = 64 - 8 * size;
                Value::Int(((v << shift) as i64) >> shift)
            }
            K_F32 => Value::Float(f32::from_le_bytes(
                Self::bytes(b, o, 4, name)?.try_into().unwrap(),
            ) as f64),
            K_F64 => Value::Float(f64::from_le_bytes(
                Self::bytes(b, o, 8, name)?.try_into().unwrap(),
            )),
            K_TYPEDEF => match self.inner(t) {
                Some(i) => self.value(i, b, o, depth + 1, left)?,
                None => Value::Raw(t.kind),
            },
            K_ENUM => {
                let v = Self::uint(b, o, t.size, name)?;
                let n = t
                    .values
                    .iter()
                    .find(|(_, x)| *x == v)
                    .map(|(n, _)| n.clone())
                    .unwrap_or_default();
                Value::Enum(n, v)
            }
            k if (K_BM8..=K_BM64).contains(&k) => {
                let v = Self::uint(b, o, t.size, name)?;
                let en = self.inner(t).map(|e| self.types.resolve(e));
                let names = (0..64u64)
                    .filter(|i| v >> i & 1 == 1)
                    .map(|i| {
                        en.and_then(|e| e.values.iter().find(|(_, x)| *x == i))
                            .map_or_else(|| format!("#{i}"), |(n, _)| n.clone())
                    })
                    .collect();
                Value::Flags(names, v)
            }
            K_STRUCT => {
                let mut chain = Vec::new();
                let mut cur = Some(t);
                while let Some(c) = cur.filter(|c| c.kind == K_STRUCT) {
                    chain.push(c);
                    cur = self.inner(c);
                }
                let mut out = Vec::new();
                for c in chain.iter().rev() {
                    for f in &c.fields {
                        let v = match f.type_name.as_deref().and_then(|n| self.types.get(n)) {
                            Some(ft) => {
                                self.value(ft, b, o + f.offset as usize, depth + 1, left)?
                            }
                            None => Value::Null,
                        };
                        out.push((f.name.clone(), v));
                    }
                }
                Value::Struct(out)
            }
            K_STATIC_ARRAY => {
                let el = self
                    .inner(t)
                    .ok_or_else(|| err(format!("{name}: element type not reflected")))?;
                let n = t.count as usize;
                let es = if el.size > 0 {
                    el.size as usize
                } else if n > 0 {
                    t.size as usize / n
                } else {
                    0
                };
                (0..n)
                    .map(|i| self.value(el, b, o + i * es, depth + 1, left))
                    .collect::<Result<Vec<_>>>()
                    .map(Value::Array)?
            }
            K_OBJECT_REF | K_GUID => Value::Guid(Self::bytes(b, o, 16, name)?.try_into().unwrap()),
            K_BLOB_ARRAY => {
                let n = Self::uint(b, o + 4, 4, name)? as usize;
                if n == 0 {
                    return Ok(Value::Array(Vec::new()));
                }
                if n > self.max_array {
                    return Err(err(format!("{name}: {n} elements")));
                }
                let el = self
                    .inner(t)
                    .ok_or_else(|| err(format!("{name}: element type not reflected")))?;
                let base = Self::rel(b, o, o, name)?;
                let es = el.size as usize;
                Self::bytes(
                    b,
                    base,
                    n.checked_mul(es).ok_or_else(|| err(name.to_string()))?,
                    name,
                )?;
                if self.types.resolve(el).kind == K_U8 {
                    return Ok(Value::Bytes(b[base..base + n].to_vec()));
                }
                (0..n)
                    .map(|i| self.value(el, b, base + i * es, depth + 1, left))
                    .collect::<Result<Vec<_>>>()
                    .map(Value::Array)?
            }
            K_BLOB_STRING => {
                let n = Self::uint(b, o + 4, 4, name)? as usize;
                if n == 0 {
                    return Ok(Value::Str(String::new()));
                }
                let start = Self::rel(b, o, o, name)?;
                Value::Str(String::from_utf8_lossy(Self::bytes(b, start, n, name)?).into_owned())
            }
            K_BLOB_OPTIONAL => {
                let r = Self::uint(b, o, 4, name)?;
                if r == 0 {
                    return Ok(Value::Null);
                }
                let el = self
                    .inner(t)
                    .ok_or_else(|| err(format!("{name}: inner type not reflected")))?;
                self.value(el, b, Self::rel(b, o, o, name)?, depth + 1, left)?
            }
            K_BLOB_VARIANT => {
                let h = Self::uint(b, o, 4, name)? as u32;
                if h == 0 {
                    return Ok(Value::Null);
                }
                match self.types.by_hash(h) {
                    Some(vt) => Value::Variant(
                        vt.name.clone(),
                        Box::new(self.value(
                            vt,
                            b,
                            Self::rel(b, o + 4, o + 4, name)?,
                            depth + 1,
                            left,
                        )?),
                    ),
                    None => Value::Variant(format!("0x{h:08x}"), Box::new(Value::Null)),
                }
            }
            k => Value::Raw(k),
        })
    }
}

/// The type hash of a qualified name (the `.kfc`'s bundle key).
pub fn type_hash(name: &str) -> u32 {
    fnv1a32(name.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::refl::{Field, TypeRec};

    fn rec(name: &str, kind: u8, size: u32) -> TypeRec {
        TypeRec {
            name: name.into(),
            hash: fnv1a32(name.as_bytes()),
            layout: 0,
            size,
            kind,
            count: 0,
            inner: None,
            fields: vec![],
            values: vec![],
        }
    }
    fn field(name: &str, ty: &str, offset: u64) -> Field {
        Field {
            name: name.into(),
            type_name: Some(ty.into()),
            offset,
        }
    }

    #[test]
    fn decodes_structs_arrays_strings_enums_flags_and_refuses_overruns() {
        let mut v = vec![
            rec("u8", K_U8, 1),
            rec("u32", K_U32, 4),
            rec("s16", K_S16, 2),
            rec("f32", K_F32, 4),
            rec("str", K_BLOB_STRING, 8),
            rec("guid", K_OBJECT_REF, 16),
        ];
        let mut e = rec("Gender", K_ENUM, 1);
        e.inner = Some("u8".into());
        e.values = vec![("Male".into(), 0), ("Female".into(), 1)];
        v.push(e);
        let mut fl = rec("Flag", K_ENUM, 1);
        fl.values = vec![("Female".into(), 0), ("Hat".into(), 1)];
        v.push(fl);
        let mut bm = rec("Mask", K_BM32, 4);
        bm.inner = Some("Flag".into());
        v.push(bm);
        let mut arr = rec("Arr", K_BLOB_ARRAY, 8);
        arr.inner = Some("s16".into());
        v.push(arr);
        let mut bytes = rec("Bytes", K_BLOB_ARRAY, 8);
        bytes.inner = Some("u8".into());
        v.push(bytes);
        let mut st = rec("S", K_STRUCT, 56);
        st.fields = vec![
            field("name", "str", 0),
            field("g", "Gender", 8),
            field("mask", "Mask", 12),
            field("list", "Arr", 16),
            field("x", "f32", 24),
            field("ref", "guid", 28),
            field("raw", "Bytes", 44),
        ];
        v.push(st);
        let db = TypeDb::from_records(v);
        // 56 B of struct, then "hi\0\0" at 56, 2 x s16 at 60, 3 bytes at 64
        let mut b = vec![0u8; 56];
        b[0..4].copy_from_slice(&56i32.to_le_bytes());
        b[4..8].copy_from_slice(&2u32.to_le_bytes());
        b[8] = 1;
        b[12..16].copy_from_slice(&0b11u32.to_le_bytes());
        b[16..20].copy_from_slice(&(60i32 - 16).to_le_bytes());
        b[20..24].copy_from_slice(&2u32.to_le_bytes());
        b[24..28].copy_from_slice(&1.5f32.to_le_bytes());
        b[28] = 7;
        b[44..48].copy_from_slice(&(64i32 - 44).to_le_bytes());
        b[48..52].copy_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(b"hi\0\0");
        b.extend_from_slice(&(-3i16).to_le_bytes());
        b.extend_from_slice(&9i16.to_le_bytes());
        b.extend_from_slice(&[4, 5, 6]);
        let d = Decoder::new(&db);
        let s = d.decode("S", &b).unwrap();
        assert_eq!(s.get("name").str(), Some("hi"));
        assert_eq!(s.get("g").name(), Some("Female"));
        assert_eq!(
            s.get("mask").flags(),
            vec!["Female".to_string(), "Hat".to_string()]
        );
        assert_eq!(
            s.get("list")
                .items()
                .iter()
                .map(|x| x.to_json())
                .collect::<Vec<_>>(),
            vec![serde_json::json!(-3), serde_json::json!(9)]
        );
        assert_eq!(s.get("x").f32(), Some(1.5));
        assert_eq!(s.get("ref").guid().unwrap()[0], 7);
        assert!(s.get("missing").is_null());
        assert_eq!(
            s.get("raw").bytes(),
            Some(&[4u8, 5, 6][..]),
            "a u8 list is bytes"
        );
        // a list that runs past the end is an error, not a guess
        let mut short = b.clone();
        short[20..24].copy_from_slice(&100u32.to_le_bytes());
        assert!(d.decode("S", &short).is_err());
        // a path decodes one field only
        assert_eq!(d.decode_path("S", "x", &b).unwrap().f32(), Some(1.5));
        assert!(d.decode_path("S", "nope", &b).is_err());
    }

    /// Out-of-line data shared by many elements decodes once per element: an archive built so would make n x m values
    /// out of n + m. The decode stops at its budget instead.
    #[test]
    fn shared_out_of_line_data_stops_at_the_budget() {
        let mut v = vec![rec("u32", K_U32, 4)];
        let mut words = rec("Words", K_BLOB_ARRAY, 8);
        words.inner = Some("u32".into());
        let mut inner = rec("Inner", K_STRUCT, 8);
        inner.fields = vec![field("words", "Words", 0)];
        let mut inners = rec("Inners", K_BLOB_ARRAY, 8);
        inners.inner = Some("Inner".into());
        let mut outer = rec("Outer", K_STRUCT, 8);
        outer.fields = vec![field("inners", "Inners", 0)];
        v.extend([words, inner, inners, outer]);
        let db = TypeDb::from_records(v);
        // Outer at 0: n Inner at 8; every Inner's words -> the same m u32 after them
        let blob = |n: usize, m: usize| {
            let words_at = 8 + 8 * n;
            let mut b = vec![0u8; words_at + 4 * m];
            b[0..4].copy_from_slice(&8i32.to_le_bytes());
            b[4..8].copy_from_slice(&(n as u32).to_le_bytes());
            for i in 0..n {
                let o = 8 + 8 * i;
                b[o..o + 4].copy_from_slice(&((words_at - o) as i32).to_le_bytes());
                b[o + 4..o + 8].copy_from_slice(&(m as u32).to_le_bytes());
            }
            b
        };
        let d = Decoder::new(&db);
        let small = d.decode("Outer", &blob(3, 4)).unwrap();
        assert_eq!(
            small.get("inners").items().len(),
            3,
            "sharing itself is fine"
        );
        let e = d.decode("Outer", &blob(4000, 4000)).unwrap_err();
        assert!(
            e.message.contains("more values than the blob holds"),
            "{}",
            e.message
        );
    }
}
