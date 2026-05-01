use chrono::{DateTime, Utc};
use ratatui::widgets::ListState;
use std::collections::HashSet;
use tui_input::Input;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertsMode {
    Normal,
    SnoozeModal,
    AckModal,
    FilterInput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortMode {
    Age,
    Severity,
    Project,
}

impl SortMode {
    pub fn next(&self) -> Self {
        match self {
            Self::Age => Self::Severity,
            Self::Severity => Self::Project,
            Self::Project => Self::Age,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AlertItem {
    pub rule_id: String,
    pub ticket_key: String,
    pub status: pmflow_alerts::state::AlertStatus,
    pub title: String,
    pub assignee: String,
    pub age_hours: i64,
    pub project: String,
    pub severity: u8,
    pub url: String,
    pub snooze_until: Option<DateTime<Utc>>,
    pub acked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct AlertsState {
    pub items: Vec<AlertItem>,
    pub list_state: ListState,
    pub mode: AlertsMode,
    pub filter_set: HashSet<String>,
    pub sort_mode: SortMode,
    pub snooze_input: Input,
    pub last_sync: Option<DateTime<Utc>>,
}

impl Default for AlertsState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            list_state: ListState::default(),
            mode: AlertsMode::Normal,
            filter_set: HashSet::new(),
            sort_mode: SortMode::Age,
            snooze_input: Input::default(),
            last_sync: None,
        }
    }
}

impl AlertsState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn visible_items(&self) -> Vec<AlertItem> {
        let mut filtered: Vec<AlertItem> = self
            .items
            .iter()
            .filter(|item| {
                if !self.filter_set.is_empty()
                    && !self.filter_set.contains(&item.rule_id)
                    && !self.filter_set.contains(item.status.as_str())
                {
                    return false;
                }

                // Hide resolved
                if item.status == pmflow_alerts::state::AlertStatus::Resolved
                    && !self.filter_set.contains("resolved")
                {
                    return false;
                }

                true
            })
            .cloned()
            .collect();

        match self.sort_mode {
            SortMode::Age => filtered.sort_by_key(|i| -i.age_hours),
            SortMode::Severity => filtered.sort_by_key(|i| -(i.severity as i32)),
            SortMode::Project => filtered.sort_by_key(|i| i.project.clone()),
        }

        filtered
    }

    pub fn select_next(&mut self) {
        let count = self.visible_items().len();
        if count == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => {
                if i >= count.saturating_sub(1) {
                    count - 1
                } else {
                    i + 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn select_prev(&mut self) {
        let count = self.visible_items().len();
        if count == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => {
                if i == 0 {
                    0
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn get_selected(&self) -> Option<AlertItem> {
        let items = self.visible_items();
        let idx = self.list_state.selected()?;
        items.get(idx).cloned()
    }
}
