//! Kiln artwork reflection views backed by ShroudForge's canonical KFC parser.
use super::{Error, ErrorCode, Result};
use std::{collections::HashMap, path::Path};
pub const K_BOOL: u8 = 0x01;
pub const K_U8: u8 = 0x02;
pub const K_S8: u8 = 0x03;
pub const K_U16: u8 = 0x04;
pub const K_S16: u8 = 0x05;
pub const K_U32: u8 = 0x06;
pub const K_S32: u8 = 0x07;
pub const K_U64: u8 = 0x08;
pub const K_S64: u8 = 0x09;
pub const K_F32: u8 = 0x0A;
pub const K_F64: u8 = 0x0B;
pub const K_ENUM: u8 = 0x0C;
/// Bitmask8 .. Bitmask64 (0x0D..=0x10): the inner type is the flag enum (its values are bit indices).
pub const K_BM8: u8 = 0x0D;
pub const K_BM16: u8 = 0x0E;
pub const K_BM32: u8 = 0x0F;
pub const K_BM64: u8 = 0x10;
pub const K_TYPEDEF: u8 = 0x11;
pub const K_STRUCT: u8 = 0x12;
pub const K_STATIC_ARRAY: u8 = 0x13;
pub const K_BLOB_ARRAY: u8 = 0x18;
pub const K_BLOB_STRING: u8 = 0x19;
pub const K_BLOB_OPTIONAL: u8 = 0x1A;
pub const K_BLOB_VARIANT: u8 = 0x1B;
pub const K_OBJECT_REF: u8 = 0x1C;
pub const K_GUID: u8 = 0x1D;

#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub type_name: Option<String>,
    pub offset: u64,
}

#[derive(Debug, Clone)]
pub struct TypeRec {
    pub name: String,
    pub hash: u32,
    pub layout: u32,
    pub size: u32,
    pub kind: u8,
    pub count: u32,
    pub inner: Option<String>,
    pub fields: Vec<Field>,
    pub values: Vec<(String, u64)>,
}

/// Every validated reflection record of an executable, by qualified name and by hash.
pub struct TypeDb {
    pub by_name: HashMap<String, TypeRec>,
    by_hash: HashMap<u32, String>,
}

impl TypeDb {
    pub fn from_exe(path: &Path) -> Result<Self> {
        let registry = ::kfc::reflection::TypeRegistry::load_from_executable(path)
            .map_err(|error| Error::new(ErrorCode::Parse, error.to_string()))?;
        let name = |index| registry.get(index).map(|ty| ty.qualified_name.clone());
        let records = registry
            .iter()
            .map(|ty| TypeRec {
                name: ty.qualified_name.clone(),
                hash: ty.qualified_hash,
                layout: ty.internal_hash,
                size: ty.size,
                kind: ty.primitive_type as u8,
                count: ty.field_count,
                inner: ty.inner_type.and_then(name),
                fields: ty
                    .struct_fields
                    .values()
                    .map(|field| Field {
                        name: field.name.clone(),
                        type_name: name(field.r#type),
                        offset: field.data_offset,
                    })
                    .collect(),
                values: ty
                    .enum_fields
                    .values()
                    .map(|field| (field.name.clone(), field.value))
                    .collect(),
            })
            .collect();
        Ok(Self::from_records(records))
    }
    /// A database of the given records (tests, synthetic fixtures).
    pub fn from_records(recs: Vec<TypeRec>) -> TypeDb {
        let by_hash = recs.iter().map(|r| (r.hash, r.name.clone())).collect();
        TypeDb {
            by_name: recs.into_iter().map(|r| (r.name.clone(), r)).collect(),
            by_hash,
        }
    }

    pub fn get(&self, name: &str) -> Option<&TypeRec> {
        self.by_name.get(name)
    }
    pub fn by_hash(&self, h: u32) -> Option<&TypeRec> {
        self.by_hash.get(&h).and_then(|n| self.by_name.get(n))
    }
    pub fn len(&self) -> usize {
        self.by_name.len()
    }
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    /// Follows typedefs to the final record.
    pub fn resolve<'a>(&'a self, mut t: &'a TypeRec) -> &'a TypeRec {
        for _ in 0..16 {
            if t.kind != K_TYPEDEF {
                break;
            }
            match t.inner.as_deref().and_then(|n| self.get(n)) {
                Some(n) => t = n,
                None => break,
            }
        }
        t
    }

    /// A struct's field (base chain included) by name: (offset, field type).
    pub fn field<'a>(&'a self, t: &'a TypeRec, name: &str) -> Option<(u64, Option<&'a TypeRec>)> {
        let mut cur = Some(t);
        while let Some(c) = cur {
            if c.kind != K_STRUCT {
                break;
            }
            if let Some(f) = c.fields.iter().find(|f| f.name == name) {
                return Some((f.offset, f.type_name.as_deref().and_then(|n| self.get(n))));
            }
            cur = c.inner.as_deref().and_then(|n| self.get(n));
        }
        None
    }

    /// The offset of a dotted field path from the start of `type_name` (`data.hash` in UiTextureResource), with the
    /// last field's type.
    pub fn path(&self, type_name: &str, path: &str) -> Option<(u64, Option<&TypeRec>)> {
        let mut t = self.get(type_name)?;
        let mut off = 0u64;
        let mut last = None;
        for (i, seg) in path.split('.').enumerate() {
            if i > 0 {
                t = self.resolve(last?);
            }
            let (o, ft) = self.field(t, seg)?;
            off += o;
            last = ft;
        }
        Some((off, last))
    }

    /// The values of an enum type (typedefs followed).
    pub fn enum_values(&self, name: &str) -> Option<Vec<(String, u64)>> {
        let t = self.resolve(self.get(name)?);
        (t.kind == K_ENUM).then(|| t.values.clone())
    }
}
