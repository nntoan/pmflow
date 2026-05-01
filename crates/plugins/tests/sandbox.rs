mod common;

use mlua::{Lua, Value};
use pmflow_plugins::sandbox::install_sandbox;

fn sandboxed_lua() -> Lua {
    let lua = Lua::new();
    install_sandbox(&lua).unwrap();
    lua
}

#[test]
fn sandbox_denies_os_execute() {
    let lua = sandboxed_lua();
    let value: Value = lua.load("return os.execute").eval().unwrap();
    assert!(matches!(value, Value::Nil));
    assert!(lua
        .load("return os.execute('touch /tmp/pmflow-denied')")
        .exec()
        .is_err());
}

#[test]
fn sandbox_denies_io_open() {
    let lua = sandboxed_lua();
    let value: Value = lua.load("return io.open").eval().unwrap();
    assert!(matches!(value, Value::Nil));
    assert!(lua
        .load("return io.open('/etc/passwd', 'r')")
        .exec()
        .is_err());
}

#[test]
fn sandbox_denies_debug_registry() {
    let lua = sandboxed_lua();
    let value: Value = lua.load("return debug").eval().unwrap();
    assert!(matches!(value, Value::Nil));
    assert!(lua.load("return debug.getregistry()").exec().is_err());
}

#[test]
fn sandbox_denies_package_loadlib() {
    let lua = sandboxed_lua();
    let value: Value = lua.load("return package.loadlib").eval().unwrap();
    assert!(matches!(value, Value::Nil));
    assert!(lua.load("return package.loadlib('x', 'y')").exec().is_err());
}

#[test]
fn sandbox_denies_loadfile_and_env_access() {
    let lua = sandboxed_lua();
    let loadfile_value: Value = lua.load("return loadfile").eval().unwrap();
    let getenv_value: Value = lua.load("return os.getenv").eval().unwrap();
    assert!(matches!(loadfile_value, Value::Nil));
    assert!(matches!(getenv_value, Value::Nil));
}
