use chrono::{Local, TimeZone};
use insta::assert_snapshot;
use pmflow_tui::state::chat_state::{ChatMessage, ChatMode, ChatRole, ChatState, Depth};
use pmflow_tui::views::chat::render;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::Terminal;

fn fixed_time() -> chrono::DateTime<Local> {
    // 2024-01-01 12:34:56
    Local.with_ymd_and_hms(2024, 1, 1, 12, 34, 56).unwrap()
}

fn render_to_string(state: &mut ChatState, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|f| {
            let area = Rect::new(0, 0, width, height);
            render(f, area, state, None);
        })
        .unwrap();

    let buffer = terminal.backend().buffer();
    let mut lines = Vec::new();
    for y in 0..height {
        let mut line = String::new();
        for x in 0..width {
            line.push_str(buffer.cell((x, y)).unwrap().symbol());
        }
        lines.push(line);
    }
    lines.join("\n")
}

#[test]
fn test_chat_empty() {
    let mut state = ChatState::new();
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_empty", out);
}

#[test]
fn test_chat_single_user_message() {
    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::User,
        content: "What is pmflow?".to_string(),
        timestamp: fixed_time(),
        is_streaming: false,
        is_cancelled: false,
        is_error: false,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_single_user", out);
}

#[test]
fn test_chat_single_assistant_message() {
    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::Assistant,
        content: "I am a powerful terminal AI!".to_string(),
        timestamp: fixed_time(),
        is_streaming: false,
        is_cancelled: false,
        is_error: false,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_single_assistant", out);
}

#[test]
fn test_chat_conversation() {
    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::User,
        content: "Hello".to_string(),
        timestamp: fixed_time(),
        is_streaming: false,
        is_cancelled: false,
        is_error: false,
    });
    state.messages.push(ChatMessage {
        role: ChatRole::Assistant,
        content: "Hi there!".to_string(),
        timestamp: fixed_time(),
        is_streaming: false,
        is_cancelled: false,
        is_error: false,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_conversation", out);
}

#[test]
fn test_chat_streaming() {
    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::Assistant,
        content: "I am currently typing...".to_string(),
        timestamp: fixed_time(),
        is_streaming: true,
        is_cancelled: false,
        is_error: false,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_streaming", out);
}

#[test]
fn test_chat_streaming_empty() {
    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::Assistant,
        content: "".to_string(),
        timestamp: fixed_time(),
        is_streaming: true,
        is_cancelled: false,
        is_error: false,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_streaming_empty", out);
}

#[test]
fn test_chat_error() {
    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::Assistant,
        content: "Failed to reach LLM API".to_string(),
        timestamp: fixed_time(),
        is_streaming: false,
        is_cancelled: false,
        is_error: true,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_error", out);
}

#[test]
fn test_chat_cancelled() {
    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::Assistant,
        content: "I was interrupted".to_string(),
        timestamp: fixed_time(),
        is_streaming: false,
        is_cancelled: true,
        is_error: false,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_cancelled", out);
}

#[test]
fn test_chat_markdown_bold_code() {
    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::Assistant,
        content: "Here is **bold text** and `inline code`!".to_string(),
        timestamp: fixed_time(),
        is_streaming: false,
        is_cancelled: false,
        is_error: false,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_markdown_bold_code", out);
}

#[test]
fn test_chat_markdown_code_block() {
    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::Assistant,
        content: "Code block:\n```rust\nfn main() { println!(\"Hi\"); }\n```\nEnd.".to_string(),
        timestamp: fixed_time(),
        is_streaming: false,
        is_cancelled: false,
        is_error: false,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_markdown_code_block", out);
}

#[test]
fn test_chat_slash_command_mode() {
    let mut state = ChatState::new();
    state.mode = ChatMode::SlashCommand;
    state.input.insert_str("refactor");
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_slash_command", out);
}

#[test]
fn test_chat_cost_confirm() {
    let mut state = ChatState::new();
    state.show_cost_confirm = true;
    state.token_estimate = 4200;
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_cost_confirm", out);
}

#[test]
fn test_chat_depth_full() {
    let mut state = ChatState::new();
    state.depth = Depth::Full;
    let out = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_depth_full", out);
}

#[test]
fn test_chat_scroll() {
    let mut state = ChatState::new();
    for i in 0..50 {
        state.messages.push(ChatMessage {
            role: ChatRole::User,
            content: format!("Message {}", i),
            timestamp: fixed_time(),
            is_streaming: false,
            is_cancelled: false,
            is_error: false,
        });
    }
    // Set scroll to top
    state.scroll = 0;
    let out_top = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_scroll_top", out_top);

    // Set scroll to bottom (max scroll calculated during render)
    // Note: since we call render_to_string, render will clamp scroll to max_scroll if it exceeds it.
    state.scroll = 9999;
    let out_bottom = render_to_string(&mut state, 80, 24);
    assert_snapshot!("chat_scroll_bottom", out_bottom);
}

/// W4 acceptance: chat view must render markdown via md-tui's parser
/// (no custom in-house implementation). Asserts the parser is reachable
/// and that markdown text survives the chat render pipeline.
#[test]
fn chat_renders_markdown_via_md_tui() {
    let parsed =
        md_tui::parser::parse_markdown(Some("chat-message"), "# Heading\n**bold** and `code`", 80);
    assert!(
        !parsed.content().is_empty(),
        "md-tui parser must produce content for non-empty markdown input"
    );

    let mut state = ChatState::new();
    state.messages.push(ChatMessage {
        role: ChatRole::Assistant,
        content: "# Title\n\nHere is **bold** and `code` text.".to_string(),
        timestamp: fixed_time(),
        is_streaming: false,
        is_cancelled: false,
        is_error: false,
    });
    let out = render_to_string(&mut state, 80, 24);
    assert!(out.contains("Title"), "heading text must render");
    assert!(out.contains("bold"), "bold text must render");
    assert!(out.contains("code"), "inline code text must render");
}
