use mlua::{Lua, Table, Value};

use crate::error::{lua_error, Result};

pub const MEMORY_LIMIT_BYTES: usize = 8 * 1024 * 1024;

pub fn install_sandbox(lua: &Lua) -> Result<()> {
    // mlua::Lua::sandbox(true) is only available for the Luau backend. The workspace is
    // locked to lua54, so we enforce the same hardening explicitly below.
    remove_dangerous_globals(lua)?;
    lua.set_memory_limit(MEMORY_LIMIT_BYTES)
        .map_err(|err| lua_error("sandbox", err))?;
    Ok(())
}

pub(crate) fn install_pmflow_table(lua: &Lua, pmflow: Table) -> Result<()> {
    pmflow
        .set(
            "now",
            lua.create_function(|_, ()| Ok(chrono::Utc::now().to_rfc3339()))
                .map_err(|err| lua_error("sandbox", err))?,
        )
        .map_err(|err| lua_error("sandbox", err))?;
    pmflow
        .set(
            "config_get",
            lua.create_function(|_, key: String| Ok(format!("config:{key}")))
                .map_err(|err| lua_error("sandbox", err))?,
        )
        .map_err(|err| lua_error("sandbox", err))?;
    lua.globals()
        .set("pmflow", pmflow)
        .map_err(|err| lua_error("sandbox", err))?;
    Ok(())
}

fn remove_dangerous_globals(lua: &Lua) -> Result<()> {
    let globals = lua.globals();
    for name in ["dofile", "loadfile", "debug"] {
        globals
            .set(name, Value::Nil)
            .map_err(|err| lua_error("sandbox", err))?;
    }
    nil_table_fields(
        &globals,
        "os",
        &["execute", "exit", "remove", "rename", "tmpname", "getenv"],
    )?;
    nil_table_fields(&globals, "io", &["open", "popen", "input", "output"])?;
    nil_table_fields(&globals, "package", &["loadlib", "cpath"])?;
    Ok(())
}

fn nil_table_fields(globals: &Table, table_name: &str, fields: &[&str]) -> Result<()> {
    let table: Option<Table> = globals
        .get(table_name)
        .map_err(|err| lua_error("sandbox", err))?;
    if let Some(table) = table {
        for field in fields {
            table
                .set(*field, Value::Nil)
                .map_err(|err| lua_error("sandbox", err))?;
        }
    }
    Ok(())
}
