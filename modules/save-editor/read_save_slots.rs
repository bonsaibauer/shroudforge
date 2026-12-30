use crate::{date, message};
use serde_json::{Value, json};
use shroudforge_loader_config::savegame_sets as sets;
use std::{collections::BTreeMap, fs, time::SystemTime};

pub fn kind(name: &str) -> &'static str {
    if name.starts_with("character") {
        "character"
    } else if name.starts_with("world")
        || name
            .split('.')
            .next()
            .is_some_and(|stem| stem.len() == 8 && stem.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        "world"
    } else {
        "other"
    }
}
pub fn slot(name: &str) -> String {
    if let Some((stem, _)) = name.split_once(".ksd") {
        return format!("{stem}.ksd");
    }
    if name.starts_with("characters") {
        return "characters".into();
    }
    name.get(..8).unwrap_or(name).into()
}
pub fn raw(locations: &[sets::Location]) -> Result<Value, String> {
    Ok(json!(sets::files(locations, false)?.into_iter().filter(|(_,name,_)| !name.starts_with("backup/")).map(|(dir,file,path)| {
        let metadata = fs::metadata(&path).map_err(message)?;
        Ok(json!({"kind":kind(&file),"file":file,"path":path,"modified":date(metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH)),"size":metadata.len(),"steamId":locations.iter().find(|location| location.key==dir).and_then(|location| location.steam_id.clone())}))
    }).collect::<Result<Vec<_>,String>>()?))
}
pub fn logical(locations: &[sets::Location]) -> Result<Value, String> {
    let mut groups = BTreeMap::<(String, String), Vec<(String, std::path::PathBuf)>>::new();
    for (dir, name, path) in sets::files(locations, true)? {
        if !name.starts_with("backup/") {
            groups
                .entry((dir, slot(&name)))
                .or_default()
                .push((name, path));
        }
    }
    let mut rows = Vec::new();
    for ((dir, key), mut files) in groups {
        files.sort_by_key(|(name, _)| (name != &key, name.clone()));
        let (file, path) = &files[0];
        let kind = kind(file);
        let index = file
            .trim_end_matches(".ksd")
            .trim_start_matches(if kind == "world" {
                "world"
            } else {
                "character"
            })
            .parse::<u32>()
            .ok();
        let location = locations
            .iter()
            .find(|location| location.key == dir)
            .unwrap();
        let size = files.iter().try_fold(0, |total, (_, path)| {
            Ok::<_, String>(total + fs::metadata(path).map_err(message)?.len())
        })?;
        rows.push(json!({"id":format!("{dir}/{key}"),"kind":kind,"format":if file.ends_with(".ksd") {"ksd"} else if kind=="world" {"legacy-hex"} else {"legacy-characters"},"slotKey":key.trim_end_matches(".ksd"),"slotIndex":index,"primaryFile":file,"primaryPath":path,"files":files.iter().map(|(_,path)| path).collect::<Vec<_>>(),"fileCount":files.len(),"size":size,"modified":date(fs::metadata(path).map_err(message)?.modified().unwrap_or(SystemTime::UNIX_EPOCH)),"dirLabel":dir,"subdir":"","steamId":location.steam_id,"steamCloud":location.steam_id.is_some(),"hasKilnData":false,"kilnDataFiles":0}));
    }
    Ok(json!(rows))
}
pub fn old_copies(locations: &[sets::Location]) -> Result<Value, String> {
    let mut result = Vec::new();
    for location in locations {
        let folder = location.path.join("migrated");
        if folder.is_dir() {
            sets::regular(&folder)?;
            let count = fs::read_dir(&folder)
                .map_err(message)?
                .filter_map(Result::ok)
                .filter(|entry| sets::managed(&entry.file_name().to_string_lossy()))
                .count();
            result.push(json!({"folder":folder,"count":count}));
        }
    }
    Ok(json!(result))
}
