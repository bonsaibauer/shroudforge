//! Kiln's editor display-name extraction using the migrated reflected resource views.
use super::{
    blob::{Decoder, Value},
    kfc::{fnv1a32, i32_at, u32_at, ContentHash},
    Error, ErrorCode, GameData, Result,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct Names {
    format: u32,
    pub languages: BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>,
}
type Tags = BTreeMap<String, Vec<u32>>;
fn unsupported(message: &str) -> Error {
    Error::new(ErrorCode::Unsupported, message)
}
fn array(bytes: &[u8], offset: usize, stride: usize) -> Option<(usize, usize)> {
    let count = u32_at(bytes, offset + 4)? as usize;
    if count == 0 {
        return Some((0, 0));
    }
    let base = usize::try_from(offset as i64 + i32_at(bytes, offset)? as i64).ok()?;
    (base.checked_add(count.checked_mul(stride)?)? <= bytes.len()).then_some((base, count))
}
fn string(bytes: &[u8], offset: usize) -> Option<String> {
    let (base, count) = array(bytes, offset, 1)?;
    Some(String::from_utf8_lossy(&bytes[base..base + count]).into_owned())
}
fn tag(value: &Value) -> u32 {
    value
        .guid_set()
        .map_or_else(|| value.u32().unwrap_or(0), |guid| fnv1a32(&guid))
}
fn clean(text: &str) -> String {
    let mut result = String::new();
    let mut markup = false;
    for ch in text.chars() {
        if ch == '<' {
            markup = true;
        } else if ch == '>' {
            markup = false;
        } else if !markup {
            result.push(ch);
        }
    }
    result.replace("\\n", "\n").trim().to_owned()
}
pub fn extract(game: &GameData) -> Result<Names> {
    let types = game
        .types
        .as_ref()
        .ok_or_else(|| unsupported("Game reflection unavailable for display names"))?;
    let decode = Decoder::new(types);
    let resources = |name: &str| -> Result<_> {
        let ty = types.get(name).ok_or_else(|| unsupported(name))?;
        if game
            .kfc
            .bundle(ty.hash)
            .is_some_and(|bundle| bundle.layout != ty.layout)
        {
            return Err(unsupported("Game executable and data layouts differ"));
        }
        Ok(game
            .kfc
            .resources_of_type(ty.hash)
            .into_iter()
            .filter(|(_, key)| key.part == 0)
            .collect::<Vec<_>>())
    };
    let one = |name: &str| -> Result<Value> {
        let entries = resources(name)?;
        let (index, _) = entries.first().ok_or_else(|| unsupported(name))?;
        decode.decode(name, &game.kfc.read(*index)?)
    };
    let collection = one("keen::LocaTagCollectionResource")?;
    let id_offset = types
        .path("keen::LocaTagResource", "id")
        .map_or(0, |(offset, _)| offset as usize);
    let text_offset = types
        .path("keen::LocaTagResource", "text")
        .map_or(4, |(offset, _)| offset as usize);
    let stride = types
        .get("keen::LocaTagResource")
        .map_or(24, |ty| ty.size as usize);
    let mut tables = BTreeMap::new();
    for language in collection.get("languages").items() {
        let Some(code) = language.get("language").name() else {
            continue;
        };
        let hash = language.at("data.hash");
        let content = ContentHash {
            size: hash.get("size").u32().unwrap_or(0),
            h: [
                hash.get("hash0").u32().unwrap_or(0),
                hash.get("hash1").u32().unwrap_or(0),
                hash.get("hash2").u32().unwrap_or(0),
            ],
        };
        let bytes = game.kfc.read_content(&content)?;
        let (base, count) =
            array(&bytes, 0, stride).ok_or_else(|| unsupported("Invalid game language table"))?;
        let mut table = BTreeMap::new();
        for index in 0..count {
            let offset = base + stride * index;
            if let (Some(id), Some(text)) = (
                u32_at(&bytes, offset + id_offset),
                string(&bytes, offset + text_offset),
            ) {
                table.insert(id, clean(&text));
            }
        }
        tables.insert(code.replace('_', "-").to_lowercase(), table);
    }
    let mut items = Tags::new();
    let mut item_guids = BTreeMap::new();
    for (index, key) in resources("keen::ItemInfo")? {
        let value = decode.decode("keen::ItemInfo", &game.kfc.read(index)?)?;
        if let Some(id) = value.get("itemId").u32() {
            let tags = vec![tag(value.get("name"))];
            items.insert(id.to_string(), tags.clone());
            item_guids.insert(key.guid, tags);
        }
    }
    let tree = one("keen::SkillTreeResource")?;
    let skills: Tags = tree
        .get("nodes")
        .items()
        .iter()
        .filter_map(|node| {
            Some((
                node.get("id").u32()?.to_string(),
                vec![tag(node.get("name"))],
            ))
        })
        .collect();
    let mut knowledge = items.clone();
    let recipes = one("keen::RecipeRegistryResource")?;
    for recipe in recipes.get("recipes").items() {
        let Some(id) = recipe.get("recipeId").u32() else {
            continue;
        };
        let mut tags = vec![tag(recipe.get("recipeName"))];
        if let Some(output) = recipe.get("output").items().first() {
            if let Some(found) = output
                .get("item")
                .u32()
                .and_then(|id| items.get(&id.to_string()))
                .or_else(|| {
                    output
                        .get("itemRef")
                        .guid()
                        .and_then(|guid| item_guids.get(&guid))
                })
            {
                tags.extend(found);
            }
        }
        knowledge.insert(id.to_string(), tags);
    }
    let sections = [
        ("items", items),
        ("skills", skills),
        ("knowledge", knowledge),
    ];
    let english = tables.get("en-us");
    let languages = tables
        .iter()
        .map(|(code, table)| {
            let sections = sections
                .iter()
                .map(|(section, entries)| {
                    let entries = entries
                        .iter()
                        .filter_map(|(id, candidates)| {
                            let find = |table: &BTreeMap<u32, String>| {
                                candidates
                                    .iter()
                                    .filter(|id| **id != 0)
                                    .filter_map(|id| table.get(id))
                                    .find(|text| !text.is_empty())
                                    .cloned()
                            };
                            find(table)
                                .or_else(|| english.and_then(find))
                                .map(|text| (id.clone(), text))
                        })
                        .collect();
                    (section.to_string(), entries)
                })
                .collect();
            (code.clone(), sections)
        })
        .collect();
    Ok(Names {
        format: 1,
        languages,
    })
}
