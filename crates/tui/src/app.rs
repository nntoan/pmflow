use crate::keymap::{Action, Keymap};
use crate::models::dashboard::DashboardModel;
use crate::mouse::{HitRegion, HitTarget, MouseDispatcher, MouseOutcome};
use crate::state::alerts_state::AlertsState;
use crate::state::chat_state::ChatState;
use crate::state::help_state::HelpState;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, MouseEvent};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};
use tracing::info;

/// Possible views in the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Dashboard,
    Chat,
    Alerts,
    Help,
    Plugins,
}

/// Messages that can mutate the application state (Update in MVU).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Quit,
    SwitchView(View),
    Tick,
    Action(Action),
}

impl From<Action> for Msg {
    fn from(a: Action) -> Self {
        match a {
            Action::Quit => Msg::Quit,
            Action::SwitchView(v) => Msg::SwitchView(v),
            other => Msg::Action(other),
        }
    }
}

/// The main application state (Model in MVU).
pub struct AppState {
    pub should_quit: bool,
    pub current_view: View,
    pub previous_view: View,
    pub keymap: Keymap,
    pub mouse: MouseDispatcher,
    /// Hit regions registered during the *current* render pass.
    /// Cleared by [`AppState::begin_frame`] before each redraw.
    pub hit_regions: Vec<HitRegion>,
    /// URL queued by a chat-link click; runtime drains via
    /// [`AppState::take_pending_open_url`] and invokes `open::that`.
    pub pending_open_url: Option<String>,
    pub dashboard: DashboardModel,
    pub chat_state: ChatState<'static>,
    pub alerts_state: AlertsState,
    pub help_state: HelpState,
    pub plugins_state: crate::state::plugins_state::PluginsState,
    pub plugin_integration: crate::plugin_integration::PluginIntegration,
    pub toasts: crate::toast::ToastQueue,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        Self {
            should_quit: false,
            current_view: View::Dashboard,
            previous_view: View::Dashboard,
            keymap: Keymap::new(),
            mouse: MouseDispatcher::new(),
            hit_regions: Vec::new(),
            pending_open_url: None,
            dashboard: DashboardModel::default(),
            chat_state: ChatState::new(),
            alerts_state: AlertsState::new(),
            help_state: HelpState::new(),
            plugins_state: crate::state::plugins_state::PluginsState::new(),
            plugin_integration: crate::plugin_integration::PluginIntegration::empty(),
            toasts: crate::toast::ToastQueue::default(),
        }
    }

    pub fn new_from_config(config: &pmflow_common::config::Config) -> Self {
        if config.bitbucket.is_none() {
            info!("Bitbucket integration disabled (no config block present)");
        }

        Self {
            dashboard: DashboardModel::from_config(config),
            ..Self::new()
        }
    }

    pub fn boot_plugins(&mut self, config: &pmflow_common::config::Config) {
        self.plugin_integration =
            crate::plugin_integration::PluginIntegration::boot(config, &mut self.toasts);
        self.plugins_state.set_rows(self.plugin_integration.rows());
    }

    pub fn poll_plugin_events(&mut self) {
        self.plugin_integration.poll_events(&mut self.toasts);
        self.plugins_state.set_rows(self.plugin_integration.rows());
        self.toasts.tick();
    }

    /// Clear hit regions at the start of every render frame.
    pub fn begin_frame(&mut self) {
        self.hit_regions.clear();
    }

    /// Register an interactive region for the current frame.
    pub fn register_hit_region(&mut self, rect: Rect, target: HitTarget) {
        self.hit_regions.push(HitRegion::new(rect, target));
    }

    /// Drain any URL queued by a chat-link click.
    pub fn take_pending_open_url(&mut self) -> Option<String> {
        self.pending_open_url.take()
    }

    /// Translates a terminal event into a `Msg`.
    pub fn handle_terminal_event(&mut self, event: Event) -> Option<Msg> {
        match event {
            Event::Key(key) if key.kind == KeyEventKind::Press => self.handle_key_event(key),
            Event::Mouse(m) => self.handle_mouse_event(m),
            _ => None,
        }
    }

    fn handle_key_event(&self, key: KeyEvent) -> Option<Msg> {
        if self.current_view == View::Help {
            return Some(Msg::Action(Action::CloseHelp));
        }
        // Esc preserved as Quit in non-chat views to keep legacy behavior
        // (the typed `Keymap` does not bind Esc globally).
        if key.code == KeyCode::Esc && self.current_view != View::Chat {
            return Some(Msg::Quit);
        }
        self.keymap.resolve(self.current_view, key).map(Msg::from)
    }

    fn handle_mouse_event(&mut self, event: MouseEvent) -> Option<Msg> {
        match self.mouse.dispatch(event, &self.hit_regions)? {
            MouseOutcome::Action(a) => Some(Msg::from(a)),
            MouseOutcome::OpenUrl(url) => {
                self.pending_open_url = Some(url);
                None
            }
        }
    }

    /// Applies a `Msg` to the current state (Update in MVU).
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Quit => {
                self.should_quit = true;
            }
            Msg::SwitchView(view) => {
                if view == View::Help {
                    self.previous_view = self.current_view;
                }
                self.current_view = view;
            }
            Msg::Tick => {}
            Msg::Action(Action::ShowHelp) => {
                if self.current_view != View::Help {
                    self.previous_view = self.current_view;
                    self.current_view = View::Help;
                    self.help_state.scroll = 0;
                }
            }
            Msg::Action(Action::CloseHelp) => {
                self.current_view = self.previous_view;
            }
            Msg::Action(Action::ScrollUp) if self.current_view == View::Alerts => {
                self.alerts_state.select_prev();
            }
            Msg::Action(Action::ScrollDown) if self.current_view == View::Alerts => {
                self.alerts_state.select_next();
            }
            Msg::Action(Action::SnoozePrompt) if self.current_view == View::Alerts => {
                if self.alerts_state.get_selected().is_some() {
                    self.alerts_state.mode = crate::state::alerts_state::AlertsMode::SnoozeModal;
                }
            }
            Msg::Action(Action::Ack) if self.current_view == View::Alerts => {
                if self.alerts_state.get_selected().is_some() {
                    self.alerts_state.mode = crate::state::alerts_state::AlertsMode::AckModal;
                }
            }
            Msg::Action(Action::CycleSort) if self.current_view == View::Alerts => {
                self.alerts_state.sort_mode = self.alerts_state.sort_mode.next();
            }
            Msg::Action(Action::FilterChip(idx)) if self.current_view == View::Alerts => {
                if let Some(chip) = crate::views::alerts::FILTER_CHIPS.get(idx as usize) {
                    if *chip == "all" {
                        self.alerts_state.filter_set.clear();
                    } else if self.alerts_state.filter_set.contains(*chip) {
                        self.alerts_state.filter_set.remove(*chip);
                    } else {
                        self.alerts_state.filter_set.insert((*chip).to_string());
                    }
                }
            }
            Msg::Action(Action::OpenInBrowser) if self.current_view == View::Alerts => {
                if let Some(sel) = self.alerts_state.get_selected() {
                    self.pending_open_url = Some(sel.url.clone());
                }
            }
            Msg::Action(Action::ScrollUp) if self.current_view == View::Plugins => {
                self.plugins_state.select_prev();
            }
            Msg::Action(Action::ScrollDown) if self.current_view == View::Plugins => {
                self.plugins_state.select_next();
            }
            Msg::Action(Action::ChatSubmit) if self.current_view == View::Chat => {
                let text = self.chat_state.input.lines().join("\n");
                let trimmed = text.trim();
                if trimmed == "/plugins" {
                    self.chat_state.input = ratatui_textarea::TextArea::default();
                    self.previous_view = self.current_view;
                    self.current_view = View::Plugins;
                }
            }
            Msg::Action(Action::SelectProject(idx)) => {
                self.select_project(idx);
            }
            Msg::Action(Action::NextProject) => {
                self.select_project(self.dashboard.active_project_idx.saturating_add(1));
            }
            Msg::Action(Action::PrevProject) => {
                let project_count = self.dashboard.projects.len().max(1);
                self.select_project(self.dashboard.active_project_idx + project_count - 1);
            }
            Msg::Action(_) => {
                // Action variants without dedicated state changes are
                // forwarded to view-specific handlers (T29+). No-op here.
            }
        }
    }

    fn select_project(&mut self, idx: usize) {
        let project_count = self.dashboard.projects.len().max(1);
        let next_idx = idx % project_count;
        self.dashboard.active_project_idx = next_idx;
        if let Some(name) = self.dashboard.projects.get(next_idx) {
            self.dashboard.project_name = name.clone();
            self.dashboard.project_current = next_idx + 1;
        }
    }
}

/// Main render function (View in MVU).
pub fn render(f: &mut Frame, app: &mut AppState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Min(0),    // Body
            Constraint::Length(3), // Footer
        ])
        .split(f.area());

    // Header
    let header_text = vec![Line::from(vec![
        Span::styled(" pmflow ", Style::default().fg(Color::Yellow)),
        Span::raw(format!("| Current View: {:?}", app.current_view)),
    ])];
    let header =
        Paragraph::new(header_text).block(Block::default().borders(Borders::ALL).title("Header"));
    f.render_widget(header, chunks[0]);

    // Body (View router placeholder)
    if app.current_view == View::Chat {
        crate::views::chat::render(f, chunks[1], &mut app.chat_state, None);
    } else if app.current_view == View::Alerts {
        crate::views::alerts::render(f, chunks[1], &mut app.alerts_state, &mut app.hit_regions);
    } else if app.current_view == View::Help {
        crate::views::help::render(f, chunks[1], &mut app.help_state);
    } else if app.current_view == View::Plugins {
        crate::views::plugins::render(f, chunks[1], &mut app.plugins_state);
    } else {
        match app.current_view {
            View::Dashboard => {
                // Previously: "Dashboard View (T27-T30: Widgets pending)".
                crate::views::dashboard::render(f, chunks[1], &app.dashboard);
            }
            _ => {
                let body =
                    Paragraph::new("").block(Block::default().borders(Borders::ALL).title("Body"));
                f.render_widget(body, chunks[1]);
            }
        }
    }

    // Footer
    let footer_text = "Press '1'-'3' to switch views | '?' for help | 'q' to quit";
    let footer =
        Paragraph::new(footer_text).block(Block::default().borders(Borders::ALL).title("Footer"));
    f.render_widget(footer, chunks[2]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    #[test]
    fn test_app_initializes() {
        let app = AppState::new();
        assert_eq!(app.current_view, View::Dashboard);
        assert!(!app.should_quit);
    }

    #[test]
    fn test_key_event_produces_correct_msg() {
        let app = AppState::new();

        // Test quit
        let quit_key = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::empty());
        assert_eq!(app.handle_key_event(quit_key), Some(Msg::Quit));

        let esc_key = KeyEvent::new(KeyCode::Esc, KeyModifiers::empty());
        assert_eq!(app.handle_key_event(esc_key), Some(Msg::Quit));

        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(app.handle_key_event(ctrl_c), Some(Msg::Quit));

        // Test views
        let key_1 = KeyEvent::new(KeyCode::Char('1'), KeyModifiers::empty());
        assert_eq!(
            app.handle_key_event(key_1),
            Some(Msg::SwitchView(View::Dashboard))
        );

        let key_2 = KeyEvent::new(KeyCode::Char('2'), KeyModifiers::empty());
        assert_eq!(
            app.handle_key_event(key_2),
            Some(Msg::SwitchView(View::Chat))
        );

        let key_3 = KeyEvent::new(KeyCode::Char('3'), KeyModifiers::empty());
        assert_eq!(
            app.handle_key_event(key_3),
            Some(Msg::SwitchView(View::Alerts))
        );

        let key_help = KeyEvent::new(KeyCode::Char('?'), KeyModifiers::empty());
        assert_eq!(
            app.handle_key_event(key_help),
            Some(Msg::Action(Action::ShowHelp))
        );

        // Ignored
        let unhandled = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::empty());
        assert_eq!(app.handle_key_event(unhandled), None);
    }

    #[test]
    fn test_update_transitions_model_state() {
        let mut app = AppState::new();

        // Switch view
        app.update(Msg::SwitchView(View::Chat));
        assert_eq!(app.current_view, View::Chat);

        app.update(Msg::SwitchView(View::Help));
        assert_eq!(app.current_view, View::Help);

        app.update(Msg::Action(Action::CloseHelp));
        assert_eq!(app.current_view, View::Chat);

        // Quit
        app.update(Msg::Quit);
        assert!(app.should_quit);
    }

    #[test]
    fn appstate_select_project_updates_active_idx() {
        let mut app = AppState::new();
        app.dashboard.projects = vec!["PRJ".into(), "OPS".into(), "ENG".into()];
        app.dashboard.active_project_idx = 0;

        app.update(Msg::Action(Action::SelectProject(2)));

        assert_eq!(app.dashboard.active_project_idx, 2);
    }

    #[test]
    fn appstate_select_project_wraps_modulo_len() {
        let mut app = AppState::new();
        app.dashboard.projects = vec!["PRJ".into(), "OPS".into(), "ENG".into()];

        app.update(Msg::Action(Action::SelectProject(7)));

        assert_eq!(app.dashboard.active_project_idx, 1);
    }

    #[test]
    fn appstate_next_project_advances_idx() {
        let mut app = AppState::new();
        app.dashboard.projects = vec!["PRJ".into(), "OPS".into(), "ENG".into()];
        app.dashboard.active_project_idx = 0;

        app.update(Msg::Action(Action::NextProject));

        assert_eq!(app.dashboard.active_project_idx, 1);
    }

    #[test]
    fn appstate_select_project_syncs_header_fields() {
        let mut app = AppState::new();
        app.dashboard.projects = vec!["PRJ".into(), "OPS".into(), "ENG".into()];
        app.dashboard.project_name = "PRJ".into();
        app.dashboard.project_current = 1;
        app.dashboard.project_total = 3;

        app.update(Msg::Action(Action::SelectProject(2)));
        assert_eq!(app.dashboard.active_project_idx, 2);
        assert_eq!(app.dashboard.project_name, "ENG");
        assert_eq!(app.dashboard.project_current, 3);

        app.update(Msg::Action(Action::NextProject));
        assert_eq!(app.dashboard.active_project_idx, 0);
        assert_eq!(app.dashboard.project_name, "PRJ");
        assert_eq!(app.dashboard.project_current, 1);
    }
}
