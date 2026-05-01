use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

/// Possible views in the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Dashboard,
    Chat,
    Alerts,
    Help,
}

/// Messages that can mutate the application state (Update in MVU).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Quit,
    SwitchView(View),
    Tick,
}

/// The main application state (Model in MVU).
pub struct AppState {
    pub should_quit: bool,
    pub current_view: View,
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
        }
    }

    /// Translates a terminal event into a `Msg`.
    pub fn handle_terminal_event(&self, event: Event) -> Option<Msg> {
        if let Event::Key(key) = event {
            // Only process key presses, ignore key releases
            if key.kind == KeyEventKind::Press {
                return self.handle_key_event(key);
            }
        }
        None
    }

    /// Handles a key press event.
    fn handle_key_event(&self, key: KeyEvent) -> Option<Msg> {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => Some(Msg::Quit),
            KeyCode::Char('c')
                if key
                    .modifiers
                    .contains(crossterm::event::KeyModifiers::CONTROL) =>
            {
                Some(Msg::Quit)
            }
            KeyCode::Char('1') => Some(Msg::SwitchView(View::Dashboard)),
            KeyCode::Char('2') => Some(Msg::SwitchView(View::Chat)),
            KeyCode::Char('3') => Some(Msg::SwitchView(View::Alerts)),
            KeyCode::Char('?') => Some(Msg::SwitchView(View::Help)),
            _ => None,
        }
    }

    /// Applies a `Msg` to the current state (Update in MVU).
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Quit => {
                self.should_quit = true;
            }
            Msg::SwitchView(view) => {
                self.current_view = view;
            }
            Msg::Tick => {}
        }
    }
}

/// Main render function (View in MVU).
pub fn render(f: &mut Frame, app: &AppState) {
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
    let body_text = match app.current_view {
        View::Dashboard => "Dashboard View (T27-T30: Widgets pending)",
        View::Chat => "Chat View (T31: pending)",
        View::Alerts => "Alerts View (T32: pending)",
        View::Help => "Help Overlay (T35: pending)",
    };
    let body =
        Paragraph::new(body_text).block(Block::default().borders(Borders::ALL).title("Body"));
    f.render_widget(body, chunks[1]);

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
            Some(Msg::SwitchView(View::Help))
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

        // Quit
        app.update(Msg::Quit);
        assert!(app.should_quit);
    }
}
