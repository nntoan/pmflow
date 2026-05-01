use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mlua::{Lua, Table};
use pmflow_common::config::PluginsConfig;
use sha2::{Digest, Sha256};
use tokio::runtime::{Builder, Handle};
use tracing::{error, warn};

use crate::error::{lua_error, PluginError, Result};
use crate::registrations::{
    parse_alert_rule, parse_chat_command, parse_hook, parse_widget, AlertRuleContext,
    ChatCommandContext, HookEvent, PluggedAlertRule, PluggedChatCommand, PluggedWidget,
    PluginRegistrations, WidgetContext, WidgetZone,
};
use crate::sandbox::{install_pmflow_table, install_sandbox};
use crate::watcher::PluginWatcher;

const DISABLE_AFTER_ERRORS: u32 = 3;

#[derive(Debug, Clone, Default)]
pub struct PluginPaths {
    pub paths: Vec<PathBuf>,
}

impl From<PluginsConfig> for PluginPaths {
    fn from(config: PluginsConfig) -> Self {
        Self {
            paths: config.paths,
        }
    }
}

impl From<&PluginsConfig> for PluginPaths {
    fn from(config: &PluginsConfig) -> Self {
        Self {
            paths: config.paths.clone(),
        }
    }
}

pub struct LoadedPlugin {
    pub id: String,
    pub path: PathBuf,
    pub registrations: PluginRegistrations,
    pub consecutive_errors: Cell<u32>,
    pub disabled: Cell<bool>,
    lua: Lua,
}

impl LoadedPlugin {
    pub fn lua(&self) -> &Lua {
        &self.lua
    }
}

pub struct PluginHost {
    plugins: HashMap<String, LoadedPlugin>,
    dirs: Vec<PathBuf>,
    watcher: Option<PluginWatcher>,
}

impl PluginHost {
    pub fn empty() -> Self {
        Self {
            plugins: HashMap::new(),
            dirs: Vec::new(),
            watcher: None,
        }
    }

    pub fn discover(config: impl Into<PluginPaths>) -> Result<Self> {
        let dirs = plugin_dirs(config.into());
        let mut host = Self {
            plugins: HashMap::new(),
            dirs,
            watcher: None,
        };
        host.reload_all()?;
        Ok(host)
    }

    pub fn discover_with_watcher(config: impl Into<PluginPaths>) -> Result<Self> {
        let mut host = Self::discover(config)?;
        let dirs = host.dirs.clone();
        host.watcher = Some(PluginWatcher::watch(dirs)?);
        Ok(host)
    }

    pub fn reload_pending(&mut self) -> Result<Vec<String>> {
        let mut reloaded = Vec::new();
        let Some(watcher) = &self.watcher else {
            return Ok(reloaded);
        };
        for path in watcher.changed_paths() {
            if self.is_allowed_plugin_file(&path) {
                let plugin = self.reload_file(&path)?;
                reloaded.push(plugin.id.clone());
            }
        }
        Ok(reloaded)
    }

    pub fn reload_all(&mut self) -> Result<()> {
        self.plugins.clear();
        for file in self.plugin_files()? {
            match Self::load_plugin_file(&file) {
                Ok(plugin) => {
                    self.plugins.insert(plugin.id.clone(), plugin);
                }
                Err(err) => warn!(error = %err, path = %file.display(), "plugin load failed"),
            }
        }
        Ok(())
    }

    pub fn reload_file(&mut self, path: &Path) -> Result<&LoadedPlugin> {
        let plugin = Self::load_plugin_file(path)?;
        let id = plugin.id.clone();
        self.plugins.insert(id.clone(), plugin);
        self.plugins
            .get(&id)
            .ok_or_else(|| PluginError::InvalidRegistration {
                plugin_id: id,
                message: "reloaded plugin missing from registry".to_owned(),
            })
    }

    pub fn load_plugin_file(path: &Path) -> Result<LoadedPlugin> {
        let content = fs::read_to_string(path).map_err(|source| PluginError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let id = plugin_id(path, &content);
        let lua = Lua::new();
        install_sandbox(&lua)?;
        let registrations = Rc::new(RefCell::new(PluginRegistrations::default()));
        let pmflow = registration_table(&lua, &id, Rc::clone(&registrations))?;
        install_pmflow_table(&lua, pmflow)?;
        lua.load(&content)
            .set_name(path.to_string_lossy().as_ref())
            .exec()
            .map_err(|err| lua_error(&id, err))?;
        let registrations = std::mem::take(&mut *registrations.borrow_mut());
        Ok(LoadedPlugin {
            id,
            path: path.to_path_buf(),
            registrations,
            consecutive_errors: Cell::new(0),
            disabled: Cell::new(false),
            lua,
        })
    }

    pub fn alert_rules(&self) -> Vec<&PluggedAlertRule> {
        self.enabled_plugins()
            .flat_map(|plugin| plugin.registrations.alert_rules.iter())
            .collect()
    }

    pub fn chat_commands(&self) -> Vec<&PluggedChatCommand> {
        self.enabled_plugins()
            .flat_map(|plugin| plugin.registrations.chat_commands.iter())
            .collect()
    }

    pub fn widgets(&self, zone: WidgetZone) -> Vec<&PluggedWidget> {
        self.enabled_plugins()
            .flat_map(|plugin| plugin.registrations.widgets.iter())
            .filter(|widget| widget.zone == zone)
            .collect()
    }

    pub fn fire_hook(&self, event: HookEvent) {
        for plugin in self.enabled_plugins() {
            for hook in plugin
                .registrations
                .hooks
                .iter()
                .filter(|hook| hook.event == event.kind)
            {
                if let Err(err) = block_on(hook.fire(&plugin.lua, event.clone())) {
                    self.record_error(plugin, err);
                } else {
                    plugin.consecutive_errors.set(0);
                }
            }
        }
    }

    pub async fn evaluate_alert_rule(
        &self,
        rule_id: &str,
        ctx: AlertRuleContext,
    ) -> Result<Vec<crate::registrations::AlertEvaluation>> {
        let (plugin, rule) = self.find_alert_rule(rule_id)?;
        let result = rule.evaluate(&plugin.lua, ctx).await;
        self.apply_result(plugin, result)
    }

    pub async fn run_chat_command(
        &self,
        command: &str,
        args: Vec<String>,
        ctx: ChatCommandContext,
    ) -> Result<String> {
        let (plugin, handler) = self.find_chat_command(command)?;
        let result = handler.handle(&plugin.lua, args, ctx).await;
        self.apply_result(plugin, result)
    }

    pub async fn render_widget(
        &self,
        widget_id: &str,
        ctx: WidgetContext,
    ) -> Result<crate::registrations::WidgetRenderSpec> {
        let (plugin, widget) = self.find_widget(widget_id)?;
        let result = widget.render(&plugin.lua, ctx).await;
        self.apply_result(plugin, result)
    }

    pub fn plugin(&self, id: &str) -> Option<&LoadedPlugin> {
        self.plugins.get(id)
    }

    pub fn plugin_count(&self) -> usize {
        self.plugins.len()
    }

    fn enabled_plugins(&self) -> impl Iterator<Item = &LoadedPlugin> {
        self.plugins
            .values()
            .filter(|plugin| !plugin.disabled.get())
    }

    fn find_alert_rule(&self, rule_id: &str) -> Result<(&LoadedPlugin, &PluggedAlertRule)> {
        self.enabled_plugins()
            .find_map(|plugin| {
                plugin
                    .registrations
                    .alert_rules
                    .iter()
                    .find(|rule| rule.id == rule_id)
                    .map(|rule| (plugin, rule))
            })
            .ok_or_else(|| PluginError::InvalidRegistration {
                plugin_id: rule_id.to_owned(),
                message: "alert rule not found".to_owned(),
            })
    }

    fn find_chat_command(&self, command: &str) -> Result<(&LoadedPlugin, &PluggedChatCommand)> {
        self.enabled_plugins()
            .find_map(|plugin| {
                plugin
                    .registrations
                    .chat_commands
                    .iter()
                    .find(|handler| handler.name == command)
                    .map(|handler| (plugin, handler))
            })
            .ok_or_else(|| PluginError::InvalidRegistration {
                plugin_id: command.to_owned(),
                message: "chat command not found".to_owned(),
            })
    }

    fn find_widget(&self, widget_id: &str) -> Result<(&LoadedPlugin, &PluggedWidget)> {
        self.enabled_plugins()
            .find_map(|plugin| {
                plugin
                    .registrations
                    .widgets
                    .iter()
                    .find(|widget| widget.id == widget_id)
                    .map(|widget| (plugin, widget))
            })
            .ok_or_else(|| PluginError::InvalidRegistration {
                plugin_id: widget_id.to_owned(),
                message: "widget not found".to_owned(),
            })
    }

    fn apply_result<T>(&self, plugin: &LoadedPlugin, result: Result<T>) -> Result<T> {
        match result {
            Ok(value) => {
                plugin.consecutive_errors.set(0);
                Ok(value)
            }
            Err(err) => {
                self.record_error(plugin, err);
                Err(PluginError::InvalidRegistration {
                    plugin_id: plugin.id.clone(),
                    message: "plugin call failed".to_owned(),
                })
            }
        }
    }

    fn record_error(&self, plugin: &LoadedPlugin, err: PluginError) {
        let count = plugin.consecutive_errors.get().saturating_add(1);
        plugin.consecutive_errors.set(count);
        error!(plugin_id = %plugin.id, error = %err, consecutive_errors = count, "plugin call failed");
        if count >= DISABLE_AFTER_ERRORS {
            plugin.disabled.set(true);
            warn!(plugin_id = %plugin.id, "plugin disabled after repeated errors");
        }
    }

    fn plugin_files(&self) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for dir in &self.dirs {
            if !dir.exists() {
                continue;
            }
            for entry in fs::read_dir(dir).map_err(|source| PluginError::Io {
                path: dir.clone(),
                source,
            })? {
                let entry = entry.map_err(|source| PluginError::Io {
                    path: dir.clone(),
                    source,
                })?;
                let path = entry.path();
                if self.is_allowed_plugin_file(&path) {
                    files.push(path);
                }
            }
        }
        files.sort();
        Ok(files)
    }

    fn is_allowed_plugin_file(&self, path: &Path) -> bool {
        path.extension().and_then(|ext| ext.to_str()) == Some("lua")
            && self
                .dirs
                .iter()
                .any(|dir| path.parent() == Some(dir.as_path()))
    }
}

fn registration_table(
    lua: &Lua,
    plugin_id: &str,
    registrations: Rc<RefCell<PluginRegistrations>>,
) -> Result<Table> {
    let table = lua
        .create_table()
        .map_err(|err| lua_error(plugin_id, err))?;
    let alert_plugin_id = plugin_id.to_owned();
    let alert_regs = Rc::clone(&registrations);
    table
        .set(
            "register_alert_rule",
            lua.create_function(move |lua, spec: Table| {
                let rule =
                    parse_alert_rule(&alert_plugin_id, lua, spec).map_err(mlua::Error::external)?;
                alert_regs.borrow_mut().alert_rules.push(rule);
                Ok(())
            })
            .map_err(|err| lua_error(plugin_id, err))?,
        )
        .map_err(|err| lua_error(plugin_id, err))?;

    let chat_plugin_id = plugin_id.to_owned();
    let chat_regs = Rc::clone(&registrations);
    table
        .set(
            "register_chat_command",
            lua.create_function(move |lua, spec: Table| {
                let command = parse_chat_command(&chat_plugin_id, lua, spec)
                    .map_err(mlua::Error::external)?;
                chat_regs.borrow_mut().chat_commands.push(command);
                Ok(())
            })
            .map_err(|err| lua_error(plugin_id, err))?,
        )
        .map_err(|err| lua_error(plugin_id, err))?;

    let widget_plugin_id = plugin_id.to_owned();
    let widget_regs = Rc::clone(&registrations);
    table
        .set(
            "register_widget",
            lua.create_function(move |lua, spec: Table| {
                let widget =
                    parse_widget(&widget_plugin_id, lua, spec).map_err(mlua::Error::external)?;
                widget_regs.borrow_mut().widgets.push(widget);
                Ok(())
            })
            .map_err(|err| lua_error(plugin_id, err))?,
        )
        .map_err(|err| lua_error(plugin_id, err))?;

    let hook_plugin_id = plugin_id.to_owned();
    table
        .set(
            "register_hook",
            lua.create_function(move |lua, spec: Table| {
                let hook = parse_hook(&hook_plugin_id, lua, spec).map_err(mlua::Error::external)?;
                registrations.borrow_mut().hooks.push(hook);
                Ok(())
            })
            .map_err(|err| lua_error(plugin_id, err))?,
        )
        .map_err(|err| lua_error(plugin_id, err))?;
    Ok(table)
}

fn plugin_dirs(config: PluginPaths) -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.insert(PathBuf::from(home).join(".config/pmflow/plugins"));
    }
    dirs.extend(config.paths);
    dirs.into_iter().collect()
}

fn plugin_id(path: &Path, content: &str) -> String {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("plugin");
    let mut hash = Sha256::new();
    hash.update(path.to_string_lossy().as_bytes());
    hash.update(content.as_bytes());
    let digest = format!("{:x}", hash.finalize());
    format!("{stem}-{}", &digest[..8])
}

fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    if let Ok(handle) = Handle::try_current() {
        handle.block_on(future)
    } else {
        match Builder::new_current_thread().enable_time().build() {
            Ok(runtime) => runtime.block_on(future),
            Err(err) => panic!("tokio current-thread runtime build failed: {err}"),
        }
    }
}
