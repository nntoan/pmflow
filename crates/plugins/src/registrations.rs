use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;
use std::time::{Duration, Instant};

use mlua::{Error as LuaError, Function, HookTriggers, Lua, RegistryKey, Table, Value, VmState};
use pmflow_domain::{Issue, Sprint};

use crate::error::{lua_error, PluginError, Result};
use crate::userdata::{IssueProxy, SprintProxy};

pub const SYNC_BUDGET: Duration = Duration::from_millis(50);
pub const CHAT_BUDGET: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetZone {
    A,
    B,
    C,
    Custom,
}

impl FromStr for WidgetZone {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value {
            "A" => Ok(Self::A),
            "B" => Ok(Self::B),
            "C" => Ok(Self::C),
            "custom" => Ok(Self::Custom),
            other => Err(format!("unsupported widget zone {other}")),
        }
    }
}

impl fmt::Display for WidgetZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::Custom => "custom",
        };
        f.write_str(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HookEventKind {
    PollComplete,
    AlertFired,
    SprintClosed,
}

impl FromStr for HookEventKind {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value {
            "poll_complete" => Ok(Self::PollComplete),
            "alert_fired" => Ok(Self::AlertFired),
            "sprint_closed" => Ok(Self::SprintClosed),
            other => Err(format!("unsupported hook event {other}")),
        }
    }
}

impl fmt::Display for HookEventKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = match self {
            Self::PollComplete => "poll_complete",
            Self::AlertFired => "alert_fired",
            Self::SprintClosed => "sprint_closed",
        };
        f.write_str(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookEvent {
    pub kind: HookEventKind,
    pub data: BTreeMap<String, String>,
}

impl HookEventKind {
    pub const ALL: [Self; 3] = [Self::PollComplete, Self::AlertFired, Self::SprintClosed];
}

impl HookEvent {
    pub fn new(kind: HookEventKind) -> Self {
        Self {
            kind,
            data: BTreeMap::new(),
        }
    }

    pub fn with_data(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.data.insert(key.into(), value.into());
        self
    }
}

#[derive(Debug, Clone, Default)]
pub struct AlertRuleContext {
    pub issues: Vec<Issue>,
    pub sprints: Vec<Sprint>,
    pub config: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct ChatCommandContext {
    pub issues: Vec<Issue>,
    pub sprints: Vec<Sprint>,
    pub config: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct WidgetContext {
    pub issues: Vec<Issue>,
    pub sprints: Vec<Sprint>,
    pub config: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlertEvaluation {
    pub ticket_key: String,
    pub severity: String,
    pub summary: String,
    pub facts: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WidgetRenderSpec {
    pub kind: String,
    pub data: LuaData,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LuaData {
    Nil,
    Boolean(bool),
    Integer(i64),
    Number(f64),
    String(String),
    Array(Vec<LuaData>),
    Object(BTreeMap<String, LuaData>),
}

#[derive(Debug)]
pub struct PluggedAlertRule {
    pub plugin_id: String,
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub(crate) evaluate: RegistryKey,
}

impl PluggedAlertRule {
    pub async fn evaluate(&self, lua: &Lua, ctx: AlertRuleContext) -> Result<Vec<AlertEvaluation>> {
        let function: Function = lua
            .registry_value(&self.evaluate)
            .map_err(|err| lua_error(&self.plugin_id, err))?;
        let table = alert_context_table(lua, ctx).map_err(|err| lua_error(&self.plugin_id, err))?;
        match tokio::time::timeout(SYNC_BUDGET, async {
            call_lua_with_budget(&self.plugin_id, lua, SYNC_BUDGET, || {
                function.call::<Table>(table)
            })
        })
        .await
        {
            Ok(Ok(result)) => {
                parse_alert_evaluations(result).map_err(|err| lua_error(&self.plugin_id, err))
            }
            Ok(Err(err)) => Err(err),
            Err(_) => Err(PluginError::Timeout {
                plugin_id: self.plugin_id.clone(),
                timeout_ms: SYNC_BUDGET.as_millis() as u64,
            }),
        }
    }
}

#[derive(Debug)]
pub struct PluggedChatCommand {
    pub plugin_id: String,
    pub name: String,
    pub description: String,
    pub(crate) handler: RegistryKey,
}

impl PluggedChatCommand {
    pub async fn handle(
        &self,
        lua: &Lua,
        args: Vec<String>,
        ctx: ChatCommandContext,
    ) -> Result<String> {
        let function: Function = lua
            .registry_value(&self.handler)
            .map_err(|err| lua_error(&self.plugin_id, err))?;
        let arg_table = lua
            .create_sequence_from(args)
            .map_err(|err| lua_error(&self.plugin_id, err))?;
        let ctx_table =
            chat_context_table(lua, ctx).map_err(|err| lua_error(&self.plugin_id, err))?;
        match tokio::time::timeout(CHAT_BUDGET, async {
            call_lua_with_budget(&self.plugin_id, lua, CHAT_BUDGET, || {
                function.call::<String>((arg_table, ctx_table))
            })
        })
        .await
        {
            Ok(Ok(result)) => Ok(result),
            Ok(Err(err)) => Err(err),
            Err(_) => Err(PluginError::Timeout {
                plugin_id: self.plugin_id.clone(),
                timeout_ms: CHAT_BUDGET.as_millis() as u64,
            }),
        }
    }
}

#[derive(Debug)]
pub struct PluggedWidget {
    pub plugin_id: String,
    pub id: String,
    pub zone: WidgetZone,
    pub title: String,
    pub(crate) render: RegistryKey,
}

impl PluggedWidget {
    pub async fn render(&self, lua: &Lua, ctx: WidgetContext) -> Result<WidgetRenderSpec> {
        let function: Function = lua
            .registry_value(&self.render)
            .map_err(|err| lua_error(&self.plugin_id, err))?;
        let table =
            widget_context_table(lua, ctx).map_err(|err| lua_error(&self.plugin_id, err))?;
        match tokio::time::timeout(SYNC_BUDGET, async {
            call_lua_with_budget(&self.plugin_id, lua, SYNC_BUDGET, || {
                function.call::<Table>(table)
            })
        })
        .await
        {
            Ok(Ok(result)) => {
                parse_widget_spec(result).map_err(|err| lua_error(&self.plugin_id, err))
            }
            Ok(Err(err)) => Err(err),
            Err(_) => Err(PluginError::Timeout {
                plugin_id: self.plugin_id.clone(),
                timeout_ms: SYNC_BUDGET.as_millis() as u64,
            }),
        }
    }
}

#[derive(Debug)]
pub struct PluggedHook {
    pub plugin_id: String,
    pub event: HookEventKind,
    pub(crate) handler: RegistryKey,
}

impl PluggedHook {
    pub async fn fire(&self, lua: &Lua, event: HookEvent) -> Result<()> {
        let function: Function = lua
            .registry_value(&self.handler)
            .map_err(|err| lua_error(&self.plugin_id, err))?;
        let table = hook_event_table(lua, event).map_err(|err| lua_error(&self.plugin_id, err))?;
        match tokio::time::timeout(SYNC_BUDGET, async {
            call_lua_with_budget(&self.plugin_id, lua, SYNC_BUDGET, || {
                function.call::<()>(table)
            })
        })
        .await
        {
            Ok(Ok(())) => Ok(()),
            Ok(Err(err)) => Err(err),
            Err(_) => Err(PluginError::Timeout {
                plugin_id: self.plugin_id.clone(),
                timeout_ms: SYNC_BUDGET.as_millis() as u64,
            }),
        }
    }
}

#[derive(Debug, Default)]
pub struct PluginRegistrations {
    pub alert_rules: Vec<PluggedAlertRule>,
    pub chat_commands: Vec<PluggedChatCommand>,
    pub widgets: Vec<PluggedWidget>,
    pub hooks: Vec<PluggedHook>,
}

pub(crate) fn parse_alert_rule(
    plugin_id: &str,
    lua: &Lua,
    table: Table,
) -> Result<PluggedAlertRule> {
    Ok(PluggedAlertRule {
        plugin_id: plugin_id.to_owned(),
        id: get_string(&table, "id", plugin_id)?,
        display_name: get_string(&table, "display_name", plugin_id)?,
        description: get_string(&table, "description", plugin_id)?,
        evaluate: lua
            .create_registry_value(get_function(&table, "evaluate", plugin_id)?)
            .map_err(|err| lua_error(plugin_id, err))?,
    })
}

pub(crate) fn parse_chat_command(
    plugin_id: &str,
    lua: &Lua,
    table: Table,
) -> Result<PluggedChatCommand> {
    let name = get_string(&table, "name", plugin_id)?;
    if !name.starts_with('/') {
        return Err(PluginError::InvalidRegistration {
            plugin_id: plugin_id.to_owned(),
            message: format!("chat command {name} must start with /"),
        });
    }
    Ok(PluggedChatCommand {
        plugin_id: plugin_id.to_owned(),
        name,
        description: get_string(&table, "description", plugin_id)?,
        handler: lua
            .create_registry_value(get_function(&table, "handler", plugin_id)?)
            .map_err(|err| lua_error(plugin_id, err))?,
    })
}

pub(crate) fn parse_widget(plugin_id: &str, lua: &Lua, table: Table) -> Result<PluggedWidget> {
    let zone = get_string(&table, "zone", plugin_id)?
        .parse()
        .map_err(|message| PluginError::InvalidRegistration {
            plugin_id: plugin_id.to_owned(),
            message,
        })?;
    Ok(PluggedWidget {
        plugin_id: plugin_id.to_owned(),
        id: get_string(&table, "id", plugin_id)?,
        zone,
        title: get_string(&table, "title", plugin_id)?,
        render: lua
            .create_registry_value(get_function(&table, "render", plugin_id)?)
            .map_err(|err| lua_error(plugin_id, err))?,
    })
}

pub(crate) fn parse_hook(plugin_id: &str, lua: &Lua, table: Table) -> Result<PluggedHook> {
    let event = get_string(&table, "event", plugin_id)?
        .parse()
        .map_err(|message| PluginError::InvalidRegistration {
            plugin_id: plugin_id.to_owned(),
            message,
        })?;
    Ok(PluggedHook {
        plugin_id: plugin_id.to_owned(),
        event,
        handler: lua
            .create_registry_value(get_function(&table, "handler", plugin_id)?)
            .map_err(|err| lua_error(plugin_id, err))?,
    })
}

fn get_string(table: &Table, key: &str, plugin_id: &str) -> Result<String> {
    let value: Value = table.get(key).map_err(|err| lua_error(plugin_id, err))?;
    match value {
        Value::String(value) => value
            .to_str()
            .map(|value| value.to_string())
            .map_err(|err| lua_error(plugin_id, err)),
        Value::Nil => Err(PluginError::InvalidRegistration {
            plugin_id: plugin_id.to_owned(),
            message: format!("missing string field {key}"),
        }),
        other => Err(PluginError::InvalidRegistration {
            plugin_id: plugin_id.to_owned(),
            message: format!("field {key} must be string, got {other:?}"),
        }),
    }
}

fn get_function(table: &Table, key: &str, plugin_id: &str) -> Result<Function> {
    let value: Value = table.get(key).map_err(|err| lua_error(plugin_id, err))?;
    match value {
        Value::Function(function) => Ok(function),
        Value::Nil => Err(PluginError::InvalidRegistration {
            plugin_id: plugin_id.to_owned(),
            message: format!("missing function field {key}"),
        }),
        other => Err(PluginError::InvalidRegistration {
            plugin_id: plugin_id.to_owned(),
            message: format!("field {key} must be function, got {other:?}"),
        }),
    }
}

fn alert_context_table(lua: &Lua, ctx: AlertRuleContext) -> mlua::Result<Table> {
    domain_context_table(lua, ctx.issues, ctx.sprints, ctx.config)
}

fn chat_context_table(lua: &Lua, ctx: ChatCommandContext) -> mlua::Result<Table> {
    domain_context_table(lua, ctx.issues, ctx.sprints, ctx.config)
}

fn widget_context_table(lua: &Lua, ctx: WidgetContext) -> mlua::Result<Table> {
    domain_context_table(lua, ctx.issues, ctx.sprints, ctx.config)
}

fn domain_context_table(
    lua: &Lua,
    issues: Vec<Issue>,
    sprints: Vec<Sprint>,
    config: BTreeMap<String, String>,
) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    let issue_values = issues
        .into_iter()
        .map(|issue| lua.create_userdata(IssueProxy(issue)))
        .collect::<mlua::Result<Vec<_>>>()?;
    let sprint_values = sprints
        .into_iter()
        .map(|sprint| lua.create_userdata(SprintProxy(sprint)))
        .collect::<mlua::Result<Vec<_>>>()?;
    let config_table = lua.create_table()?;
    for (key, value) in config {
        config_table.set(key, value)?;
    }
    table.set("issues", lua.create_sequence_from(issue_values)?)?;
    table.set("sprints", lua.create_sequence_from(sprint_values)?)?;
    table.set("config", config_table)?;
    table.set("now", chrono::Utc::now().to_rfc3339())?;
    Ok(table)
}

fn hook_event_table(lua: &Lua, event: HookEvent) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    table.set("event", event.kind.to_string())?;
    let data = lua.create_table()?;
    for (key, value) in event.data {
        data.set(key, value)?;
    }
    table.set("data", data)?;
    Ok(table)
}

fn parse_alert_evaluations(table: Table) -> mlua::Result<Vec<AlertEvaluation>> {
    let mut evaluations = Vec::new();
    for pair in table.sequence_values::<Table>() {
        let item = pair?;
        evaluations.push(AlertEvaluation {
            ticket_key: item.get("ticket_key")?,
            severity: item.get("severity")?,
            summary: item.get("summary")?,
            facts: parse_string_map(item.get::<Option<Table>>("facts")?)?,
        });
    }
    Ok(evaluations)
}

fn parse_string_map(table: Option<Table>) -> mlua::Result<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    if let Some(table) = table {
        for pair in table.pairs::<String, Value>() {
            let (key, value) = pair?;
            map.insert(key, lua_value_to_string(value)?);
        }
    }
    Ok(map)
}

fn parse_widget_spec(table: Table) -> mlua::Result<WidgetRenderSpec> {
    Ok(WidgetRenderSpec {
        kind: table.get("kind")?,
        data: lua_data_from_value(table.get("data")?)?,
    })
}

fn lua_data_from_value(value: Value) -> mlua::Result<LuaData> {
    match value {
        Value::Nil => Ok(LuaData::Nil),
        Value::Boolean(value) => Ok(LuaData::Boolean(value)),
        Value::Integer(value) => Ok(LuaData::Integer(value)),
        Value::Number(value) => Ok(LuaData::Number(value)),
        Value::String(value) => Ok(LuaData::String(value.to_str()?.to_string())),
        Value::Table(table) => {
            if is_sequence(&table)? {
                let mut values = Vec::new();
                for item in table.sequence_values::<Value>() {
                    values.push(lua_data_from_value(item?)?);
                }
                Ok(LuaData::Array(values))
            } else {
                let mut values = BTreeMap::new();
                for pair in table.pairs::<Value, Value>() {
                    let (key, value) = pair?;
                    values.insert(lua_value_to_string(key)?, lua_data_from_value(value)?);
                }
                Ok(LuaData::Object(values))
            }
        }
        Value::Function(_) | Value::Thread(_) | Value::UserData(_) | Value::LightUserData(_) => {
            Err(LuaError::external("unsupported Lua value in render spec"))
        }
        other => Ok(LuaData::String(format!("{other:?}"))),
    }
}

fn is_sequence(table: &Table) -> mlua::Result<bool> {
    let len = table.raw_len();
    if len == 0 {
        return Ok(false);
    }
    let mut count = 0usize;
    for pair in table.clone().pairs::<Value, Value>() {
        let (key, _) = pair?;
        if !matches!(key, Value::Integer(index) if index > 0 && (index as usize) <= len) {
            return Ok(false);
        }
        count += 1;
    }
    Ok(count == len)
}

fn lua_value_to_string(value: Value) -> mlua::Result<String> {
    match value {
        Value::String(value) => Ok(value.to_str()?.to_string()),
        Value::Integer(value) => Ok(value.to_string()),
        Value::Number(value) => Ok(value.to_string()),
        Value::Boolean(value) => Ok(value.to_string()),
        Value::Nil => Ok(String::new()),
        Value::Function(_) | Value::Thread(_) | Value::UserData(_) | Value::LightUserData(_) => {
            Err(LuaError::external("unsupported Lua value as string key"))
        }
        other => Ok(format!("{other:?}")),
    }
}

fn call_lua_with_budget<T>(
    plugin_id: &str,
    lua: &Lua,
    budget: Duration,
    call: impl FnOnce() -> mlua::Result<T>,
) -> Result<T> {
    let started = Instant::now();
    let budget_ms = budget.as_millis();
    lua.set_hook(
        HookTriggers::new().every_nth_instruction(1_000),
        move |_, _| {
            if started.elapsed() >= budget {
                Err(LuaError::external(format!(
                    "lua time budget exceeded after {budget_ms}ms"
                )))
            } else {
                Ok(VmState::Continue)
            }
        },
    );
    let result = call();
    lua.remove_hook();
    match result {
        Ok(value) => Ok(value),
        Err(err) if started.elapsed() >= budget => Err(PluginError::Timeout {
            plugin_id: plugin_id.to_owned(),
            timeout_ms: budget.as_millis() as u64,
        }),
        Err(err) => Err(lua_error(plugin_id, err)),
    }
}
