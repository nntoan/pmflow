#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCommand {
    pub trigger: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpState {
    pub scroll: u16,
    pub plugin_commands: Vec<PluginCommand>,
    pub max_scroll: u16,
}

impl Default for HelpState {
    fn default() -> Self {
        Self::new()
    }
}

impl HelpState {
    pub fn new() -> Self {
        Self {
            scroll: 0,
            plugin_commands: Vec::new(),
            max_scroll: 0,
        }
    }
}
