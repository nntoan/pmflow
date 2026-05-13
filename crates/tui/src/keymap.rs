//! Keymap: dual vim+arrow bindings, view-aware action dispatch, and
//! Ctrl-R reverse-history-search overlay state.
//!
//! V1 has **no remapping** support. Future user-defined bindings will live
//! under `config.keymap` (see `crates/cli/src/config.rs` once added).
//!
//! Bindings are documented in `docs/KEYMAP.md`.

use crate::app::View;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// All actions the keymap can produce. Wired into `app::Msg` via `From`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    ShowHelp,
    CloseHelp,
    NextProject,
    PrevProject,
    SelectProject(usize),
    SwitchView(View),
    ManualRefresh { all: bool },
    ScrollUp,
    ScrollDown,
    FocusPrev,
    FocusNext,
    Drill,
    ChatSubmit,
    ChatInput(char),
    ChatHistoryUp,
    ChatHistoryDown,
    ChatReverseSearch,
    ChatEsc,
    ChatNewline,
    SnoozePrompt,
    Ack,
    OpenInBrowser,
    CycleSort,
    FilterInput,
    FilterChip(u8),
    ReloadPlugin,
    DisablePlugin,
    EnablePlugin,
    ViewSource,
}

/// The keymap. Exhaustive match on `(View, KeyEvent)` → `Action`.
///
/// V1: no remapping. Bindings are hard-coded.
#[derive(Debug, Default, Clone, Copy)]
pub struct Keymap;

impl Keymap {
    pub const fn new() -> Self {
        Self
    }

    /// Resolve a key event in a view to an action.
    /// Returns `None` if the key is not bound in that view.
    pub fn resolve(&self, view: View, key: KeyEvent) -> Option<Action> {
        // Ctrl-C is universal quit (highest precedence, even in chat).
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Some(Action::Quit);
        }

        // Chat view has its own input handling — must take precedence over
        // global bindings so `q`/`?`/`1`-`4` etc. become input characters.
        if view == View::Chat {
            return resolve_chat(key);
        }

        // Try global bindings first for non-chat views.
        if let Some(a) = resolve_global(key) {
            return Some(a);
        }

        match view {
            View::Dashboard => resolve_dashboard(key),
            View::Alerts => resolve_alerts(key),
            View::Plugins => resolve_plugins(key),
            View::Help => None,
            View::Chat => unreachable!(),
        }
    }
}

fn is_plain(key: &KeyEvent) -> bool {
    key.modifiers.is_empty() || key.modifiers == KeyModifiers::NONE
}

fn resolve_global(key: KeyEvent) -> Option<Action> {
    match (key.code, key.modifiers) {
        (KeyCode::Char('q'), m) if m.is_empty() => Some(Action::Quit),
        (KeyCode::Char('?'), m) if m.is_empty() => Some(Action::ShowHelp),
        (KeyCode::Tab, m) if m.is_empty() => Some(Action::NextProject),
        (KeyCode::BackTab, _) => Some(Action::PrevProject),
        (KeyCode::Tab, m) if m.contains(KeyModifiers::SHIFT) => Some(Action::PrevProject),
        (KeyCode::Char('1'), m) if m.is_empty() => Some(Action::SwitchView(View::Dashboard)),
        (KeyCode::Char('2'), m) if m.is_empty() => Some(Action::SwitchView(View::Chat)),
        (KeyCode::Char('3'), m) if m.is_empty() => Some(Action::SwitchView(View::Alerts)),
        (KeyCode::Char('4'), m) if m.is_empty() => Some(Action::ShowHelp),
        (KeyCode::Char('5'), m) if m.is_empty() => Some(Action::SwitchView(View::Plugins)),
        (KeyCode::Char('r'), m) if m.is_empty() => Some(Action::ManualRefresh { all: false }),
        (KeyCode::Char('R'), m) if m.is_empty() || m == KeyModifiers::SHIFT => {
            Some(Action::ManualRefresh { all: true })
        }
        _ => None,
    }
}

fn resolve_dashboard(key: KeyEvent) -> Option<Action> {
    if !is_plain(&key) {
        return None;
    }
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => Some(Action::ScrollDown),
        KeyCode::Char('k') | KeyCode::Up => Some(Action::ScrollUp),
        KeyCode::Char('h') | KeyCode::Left => Some(Action::FocusPrev),
        KeyCode::Char('l') | KeyCode::Right => Some(Action::FocusNext),
        KeyCode::Enter => Some(Action::Drill),
        _ => None,
    }
}

fn resolve_alerts(key: KeyEvent) -> Option<Action> {
    if !is_plain(&key) {
        return None;
    }
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => Some(Action::ScrollDown),
        KeyCode::Char('k') | KeyCode::Up => Some(Action::ScrollUp),
        KeyCode::Char('s') => Some(Action::SnoozePrompt),
        KeyCode::Char('a') => Some(Action::Ack),
        KeyCode::Char('o') => Some(Action::CycleSort),
        KeyCode::Char('f') => Some(Action::FilterInput),
        KeyCode::Enter => Some(Action::OpenInBrowser),
        KeyCode::Char(c) if c.is_ascii_digit() => {
            let n = c.to_digit(10).unwrap() as u8;
            Some(Action::FilterChip(n))
        }
        _ => None,
    }
}

fn resolve_plugins(key: KeyEvent) -> Option<Action> {
    if !is_plain(&key) {
        return None;
    }
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => Some(Action::ScrollDown),
        KeyCode::Char('k') | KeyCode::Up => Some(Action::ScrollUp),
        KeyCode::Char('r') => Some(Action::ReloadPlugin),
        KeyCode::Char('d') => Some(Action::DisablePlugin),
        KeyCode::Char('e') => Some(Action::EnablePlugin),
        KeyCode::Char('/') => Some(Action::FilterInput),
        KeyCode::Enter => Some(Action::ViewSource),
        _ => None,
    }
}

fn resolve_chat(key: KeyEvent) -> Option<Action> {
    // Ctrl-R → reverse-search
    if key.code == KeyCode::Char('r') && key.modifiers.contains(KeyModifiers::CONTROL) {
        return Some(Action::ChatReverseSearch);
    }
    match key.code {
        KeyCode::Esc => Some(Action::ChatEsc),
        KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => Some(Action::ChatNewline),
        KeyCode::Enter => Some(Action::ChatSubmit),
        KeyCode::Up => Some(Action::ChatHistoryUp),
        KeyCode::Down => Some(Action::ChatHistoryDown),
        KeyCode::Char(c) => {
            // SHIFT alone is fine for capitals; ignore CTRL/ALT chars except handled above.
            if key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                None
            } else {
                Some(Action::ChatInput(c))
            }
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Reverse-search overlay state
// ---------------------------------------------------------------------------

/// Overlay shown when the user hits Ctrl-R in chat.
/// Renders as: `(reverse-i-search)`query`: matched_message`.
#[derive(Debug, Clone, Default)]
pub struct ReverseSearch {
    /// All chat history entries, oldest first.
    history: Vec<String>,
    /// Current query string typed into the overlay.
    pub query: String,
    /// Cursor into matches: 0 = most recent match, increases for older matches.
    pub cursor: usize,
}

impl ReverseSearch {
    pub fn new(history: Vec<String>) -> Self {
        Self {
            history,
            query: String::new(),
            cursor: 0,
        }
    }

    /// Push a char into the query and reset cursor.
    pub fn push(&mut self, c: char) {
        self.query.push(c);
        self.cursor = 0;
    }

    pub fn pop(&mut self) {
        self.query.pop();
        self.cursor = 0;
    }

    /// Step to an older match (Ctrl-R / Up).
    pub fn older(&mut self) {
        let n = self.matches().len();
        if n == 0 {
            return;
        }
        self.cursor = (self.cursor + 1).min(n.saturating_sub(1));
    }

    /// Step back to a newer match.
    pub fn newer(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    /// All entries containing `query` (case-insensitive), most-recent first.
    pub fn matches(&self) -> Vec<&str> {
        if self.query.is_empty() {
            return Vec::new();
        }
        let needle = self.query.to_lowercase();
        self.history
            .iter()
            .rev()
            .filter(|h| h.to_lowercase().contains(&needle))
            .map(|s| s.as_str())
            .collect()
    }

    /// Currently selected match (most-recent first), if any.
    pub fn current(&self) -> Option<&str> {
        let m = self.matches();
        m.get(self.cursor).copied()
    }
}

// ---------------------------------------------------------------------------
// Slash-command mode helper (T20 hand-off)
// ---------------------------------------------------------------------------

/// Returns true when chat input begins slash-command mode.
/// Used by chat view to switch into a command-completion overlay.
pub fn is_slash_command_start(buffer_before: &str, c: char) -> bool {
    buffer_before.is_empty() && c == '/'
}
