use mlua::{Function, Lua, String as LuaString, Table};
use std::path::PathBuf;

fn export_root(authorize: &Function) -> mlua::Result<PathBuf> {
    authorize.call::<String>(()).map(PathBuf::from)
}

pub fn create(lua: &Lua, authorize: Function) -> mlua::Result<Table> {
    let blueprints = lua.create_table()?;
    blueprints.raw_set(
        "list",
        lua.create_function({
            let authorize = authorize.clone();
            move |lua, ()| {
                let root = export_root(&authorize)?;
                let items = crate::blueprint_library::list(&root).map_err(mlua::Error::runtime)?;
                let result = lua.create_table()?;
                for (index, blueprint) in items.into_iter().enumerate() {
                    let item = lua.create_table()?;
                    item.raw_set("name", blueprint.name)?;
                    item.raw_set("image", blueprint.image)?;
                    item.raw_set("source", blueprint.source)?;
                    item.raw_set("project_id", blueprint.project_id)?;
                    item.raw_set("version_id", blueprint.version_id)?;
                    item.raw_set("valid", blueprint.valid)?;
                    item.raw_set("size", blueprint.size)?;
                    item.raw_set("modified_at", blueprint.modified_at)?;
                    result.raw_set(index + 1, item)?;
                }
                Ok(result)
            }
        })?,
    )?;
    blueprints.raw_set(
        "read",
        lua.create_function({
            let authorize = authorize.clone();
            move |lua, name: String| {
                let root = export_root(&authorize)?;
                let bytes =
                    crate::blueprint_library::read(&root, &name).map_err(mlua::Error::runtime)?;
                lua.create_string(bytes)
            }
        })?,
    )?;
    blueprints.raw_set(
        "save",
        lua.create_function({
            let authorize = authorize.clone();
            move |_, (name, data): (String, LuaString)| {
                let root = export_root(&authorize)?;
                crate::blueprint_library::save(&root, &name, data.as_bytes().as_ref())
                    .map_err(mlua::Error::runtime)
            }
        })?,
    )?;
    blueprints.raw_set(
        "rename",
        lua.create_function({
            let authorize = authorize.clone();
            move |_, (name, new_name): (String, String)| {
                let root = export_root(&authorize)?;
                crate::blueprint_library::rename(&root, &name, &new_name)
                    .map_err(mlua::Error::runtime)
            }
        })?,
    )?;
    blueprints.raw_set(
        "duplicate",
        lua.create_function({
            let authorize = authorize.clone();
            move |_, (name, new_name): (String, String)| {
                let root = export_root(&authorize)?;
                crate::blueprint_library::duplicate(&root, &name, &new_name)
                    .map_err(mlua::Error::runtime)
            }
        })?,
    )?;
    blueprints.raw_set(
        "delete",
        lua.create_function({
            let authorize = authorize.clone();
            move |_, name: String| {
                let root = export_root(&authorize)?;
                crate::blueprint_library::delete(&root, &name).map_err(mlua::Error::runtime)
            }
        })?,
    )?;
    blueprints.raw_set(
        "set_cover",
        lua.create_function({
            let authorize = authorize.clone();
            move |_, (name, data): (String, LuaString)| {
                let root = export_root(&authorize)?;
                crate::blueprint_library::set_cover(&root, &name, data.as_bytes().as_ref())
                    .map_err(mlua::Error::runtime)
            }
        })?,
    )?;
    blueprints.raw_set(
        "undo_cover",
        lua.create_function(move |_, name: String| {
            let root = export_root(&authorize)?;
            crate::blueprint_library::undo_cover(&root, &name).map_err(mlua::Error::runtime)
        })?,
    )?;
    Ok(blueprints)
}
