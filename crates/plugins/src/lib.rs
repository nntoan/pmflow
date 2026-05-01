pub mod error;
pub mod host;
pub mod registrations;
pub mod sandbox;
pub mod userdata;
pub mod watcher;

pub use error::{PluginError, Result};
pub use host::{LoadedPlugin, PluginHost, PluginPaths};
pub use registrations::{
    AlertEvaluation, AlertRuleContext, ChatCommandContext, HookEvent, HookEventKind, LuaData,
    PluggedAlertRule, PluggedChatCommand, PluggedHook, PluggedWidget, WidgetContext,
    WidgetRenderSpec, WidgetZone,
};
