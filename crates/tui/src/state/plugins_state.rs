use ratatui::widgets::ListState;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contribs {
    pub commands: u32,
    pub widgets: u32,
    pub alert_rules: u32,
    pub hooks: u32,
}

impl Contribs {
    pub fn total(&self) -> u32 {
        self.commands + self.widgets + self.alert_rules + self.hooks
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginStatus {
    Loaded { version: String, contribs: Contribs },
    Error { message: String },
    Unloaded { version: Option<String> },
    Disabled { version: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginRow {
    pub name: String,
    pub path: PathBuf,
    pub status: PluginStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PluginsMode {
    #[default]
    Normal,
    Filter,
}

pub struct PluginsState {
    pub rows: Vec<PluginRow>,
    pub selected: usize,
    pub list_state: ListState,
    pub filter: String,
    pub mode: PluginsMode,
}

impl Default for PluginsState {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginsState {
    pub fn new() -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        Self {
            rows: Vec::new(),
            selected: 0,
            list_state,
            filter: String::new(),
            mode: PluginsMode::Normal,
        }
    }

    pub fn set_rows(&mut self, rows: Vec<PluginRow>) {
        self.rows = rows;
        if self.selected >= self.rows.len() {
            self.selected = self.rows.len().saturating_sub(1);
        }
        self.list_state.select(if self.rows.is_empty() {
            None
        } else {
            Some(self.selected)
        });
    }

    pub fn select_next(&mut self) {
        if self.rows.is_empty() {
            return;
        }
        self.selected = (self.selected + 1).min(self.rows.len() - 1);
        self.list_state.select(Some(self.selected));
    }

    pub fn select_prev(&mut self) {
        if self.rows.is_empty() {
            return;
        }
        self.selected = self.selected.saturating_sub(1);
        self.list_state.select(Some(self.selected));
    }

    pub fn visible_rows(&self) -> Vec<&PluginRow> {
        if self.filter.is_empty() {
            return self.rows.iter().collect();
        }
        let needle = self.filter.to_lowercase();
        self.rows
            .iter()
            .filter(|r| r.name.to_lowercase().contains(&needle))
            .collect()
    }
}
