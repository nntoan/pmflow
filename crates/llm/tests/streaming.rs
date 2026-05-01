use pmflow_llm::anthropic::parse_anthropic_sse;
use pmflow_llm::ollama::parse_ollama_jsonl;
use pmflow_llm::openai::parse_openai_sse;

#[test]
fn parses_openai_sse_streaming_chunks() {
    let input = r#"data: {"choices":[{"delta":{"content":"hel"},"finish_reason":null}]}

data: {"choices":[{"delta":{"content":"lo"},"finish_reason":"stop"}]}

data: [DONE]
"#;
    let chunks = parse_openai_sse(input);
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0].content_delta, "hel");
    assert_eq!(chunks[1].finish_reason.as_deref(), Some("stop"));
}

#[test]
fn parses_anthropic_sse_streaming_chunks() {
    let input = r#"event: content_block_delta
data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"hi"}}

event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn"}}
"#;
    let chunks = parse_anthropic_sse(input);
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0].content_delta, "hi");
    assert_eq!(chunks[1].finish_reason.as_deref(), Some("end_turn"));
}

#[test]
fn parses_ollama_jsonl_streaming_chunks() {
    let input = r#"{"message":{"role":"assistant","content":"hel"},"done":false}
{"message":{"role":"assistant","content":"lo"},"done":true,"done_reason":"stop"}
"#;
    let chunks = parse_ollama_jsonl(input);
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0].content_delta, "hel");
    assert_eq!(chunks[1].finish_reason.as_deref(), Some("stop"));
}
