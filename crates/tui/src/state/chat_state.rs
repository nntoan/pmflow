use ratatui_textarea::TextArea;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Depth {
    Minimal,
    #[default]
    Standard,
    Full,
}

impl std::fmt::Display for Depth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Depth::Minimal => write!(f, "minimal"),
            Depth::Standard => write!(f, "standard"),
            Depth::Full => write!(f, "full"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
    pub timestamp: chrono::DateTime<chrono::Local>,
    pub is_streaming: bool,
    pub is_cancelled: bool,
    pub is_error: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ChatMode {
    #[default]
    Normal,
    SlashCommand,
}

pub struct ChatState<'a> {
    pub messages: Vec<ChatMessage>,
    pub input: TextArea<'a>,
    pub depth: Depth,
    pub scroll: u16,
    pub max_scroll: u16,
    pub mode: ChatMode,
    pub pending_query: Option<String>,
    pub show_cost_confirm: bool,
    pub provider_name: String,
    pub token_estimate: usize,
}

impl<'a> Default for ChatState<'a> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> ChatState<'a> {
    pub fn new() -> Self {
        Self {
            messages: Vec::new(),
            input: TextArea::default(),
            depth: Depth::Standard,
            scroll: 0,
            max_scroll: 0,
            mode: ChatMode::Normal,
            pending_query: None,
            show_cost_confirm: false,
            provider_name: "ollama/llama3".to_string(),
            token_estimate: 0,
        }
    }
}
