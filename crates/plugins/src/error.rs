use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, PluginError>;

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("plugin io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("lua error in plugin {plugin_id}: {message}")]
    Lua { plugin_id: String, message: String },

    #[error("plugin {plugin_id} timed out after {timeout_ms}ms")]
    Timeout { plugin_id: String, timeout_ms: u64 },

    #[error("invalid plugin registration in {plugin_id}: {message}")]
    InvalidRegistration { plugin_id: String, message: String },

    #[error("notify watcher error: {0}")]
    Watcher(#[from] notify::Error),

    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
}

pub(crate) fn lua_error(plugin_id: impl Into<String>, error: mlua::Error) -> PluginError {
    PluginError::Lua {
        plugin_id: plugin_id.into(),
        message: error.to_string(),
    }
}
