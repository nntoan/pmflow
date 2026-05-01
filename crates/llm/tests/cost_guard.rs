use pmflow_llm::{
    CostDecision, Heuristic4CharsPerToken, Message, PromptCostGuard, Tiktoken, TokenCounter,
};

#[test]
fn cost_guard() {
    let guard = PromptCostGuard::new(5_000, true);
    assert_eq!(guard.check(4_999), CostDecision::Allow);
    assert!(matches!(
        guard.check(5_001),
        CostDecision::RequireConfirm(_)
    ));

    let local = PromptCostGuard::for_local_default();
    assert_eq!(local.check(usize::MAX - 1), CostDecision::Allow);
}

#[test]
fn heuristic_counts_four_chars_per_token() {
    let counter = Heuristic4CharsPerToken;
    let count = counter.count_tokens(&[Message::new("user", "1234567890123456")]);
    assert_eq!(count, 5);
}

#[test]
fn tiktoken_counts_three_fixtures_within_expected_range() {
    let counter = Tiktoken::new().unwrap();
    let fixtures = [
        vec![Message::new("user", "hello world")],
        vec![
            Message::new("system", "be concise"),
            Message::new("user", "summarize this ticket"),
        ],
        vec![
            Message::new("assistant", "{"),
            Message::new("user", "return json"),
        ],
    ];
    let counts: Vec<usize> = fixtures
        .iter()
        .map(|messages| counter.count_tokens(messages))
        .collect();
    assert!(counts[0] > 2 && counts[0] < 20);
    assert!(counts[1] > counts[0]);
    assert!(counts[2] > counts[0]);
}
