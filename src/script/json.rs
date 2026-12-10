//! `json`: reading and writing JSON text, in every sandbox. Plain data in
//! and out, as tables look over MCP.
use mlua::{Lua, Value};

/// The `json` functions (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[
    crate::api::luau(
        "json.decode",
        "(text: string) -> any",
        "The value JSON `text` holds; an error if it is not JSON.",
    ),
    crate::api::luau(
        "json.encode",
        "(value: any) -> string",
        "`value` as compact JSON text.",
    ),
];

/// Adds the `json` table.
pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let json = lua.create_table()?;
    json.set(
        "decode",
        lua.create_function(|lua, text: String| {
            let value: serde_json::Value =
                serde_json::from_str(&text).map_err(mlua::Error::external)?;
            super::give(lua, &value)
        })?,
    )?;
    json.set(
        "encode",
        lua.create_function(|lua, value: Value| Ok(super::read(lua, value)?.to_string()))?,
    )?;
    lua.globals().set("json", json)
}
