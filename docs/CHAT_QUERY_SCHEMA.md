# Chat Query Schema

This document defines the schema for chat queries and responses in the T29 chat module. The chat interface supports both natural language queries (routed via LLM) and direct slash commands.

## Query Schema

The chat router uses the `QueryPlan` struct to represent the intent and filters extracted from a user's natural language query.

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["intent", "filters"],
  "properties": {
    "intent": {
      "type": "string",
      "enum": [
        "ticket_status",
        "sprint_health",
        "assignee_workload",
        "bug_report",
        "pr_review",
        "confluence_search",
        "alert_history",
        "help"
      ]
    },
    "project": {
      "type": ["string", "null"],
      "description": "Optional project key (e.g., 'PRJ')"
    },
    "sprint": {
      "type": ["object", "string", "null"],
      "description": "active, by_name(string), by_number(u32), or last(u32)"
    },
    "time_range": {
      "type": ["object", "null"],
      "properties": {
        "start": { "type": "string" },
        "end": { "type": "string" }
      }
    },
    "filters": {
      "type": "array",
      "items": {
        "type": "object",
        "oneOf": [
          { "properties": { "status": { "type": "array", "items": { "type": "string" } } } },
          { "properties": { "assignee": { "type": "string" } } },
          { "properties": { "priority": { "type": "array", "items": { "type": "string" } } } },
          { "properties": { "ticket_key": { "type": "string" } } },
          { "properties": { "component": { "type": "string" } } }
        ]
      }
    },
    "group_by": { "type": ["string", "null"] },
    "limit": {
      "type": ["integer", "null"],
      "minimum": 1,
      "maximum": 500
    }
  }
}
```

### Slash Commands

Direct commands bypass LLM routing and are handled by the `CommandRegistry` in `crates/chat/src/commands.rs`.

- `/help`: Show chat help.
- `/projects`: List cached projects.
- `/sprint`: Show active sprint.
- `/clear`: Clear chat history.
- `/depth <minimal|standard|full>`: Set context depth.
- `/llm <provider>`: Select LLM provider.
- `/refresh`: Refresh project cache.
- `/snooze <rule_id> <ticket> <duration>`: Snooze an alert.
- `/ack <rule_id> <ticket>`: Acknowledge an alert.

## Response Shape

Responses are rendered in the TUI using the `md-tui` crate (implemented in `crates/tui/src/views/chat.rs`). The `ChatReply` struct contains the final content and any tool results.

```rust
pub struct ChatReply {
    pub content: String, // Markdown content
    pub tool_results: Vec<String>,
}
```

## Examples

### Example 1: Show stuck tickets
**User Query:** "Show me all stuck tickets in PRJ"

**JSON Payload (QueryPlan):**
```json
{
  "intent": "ticket_status",
  "project": "PRJ",
  "filters": [
    { "status": ["In Progress", "To Do"] },
    { "priority": ["High", "Highest"] }
  ],
  "limit": 10
}
```

**Sample Markdown Response:**
```markdown
### Stuck Tickets (PRJ)
The following tickets have had no activity for > 3 days:
- **PRJ-1238**: Dashboard failing to load (Assignee: @toanguye)
- **PRJ-1240**: API latency spikes (Assignee: @unassigned)
```

### Example 2: Sprint commitment delta
**User Query:** "How is our sprint looking compared to commitment?"

**JSON Payload (QueryPlan):**
```json
{
  "intent": "sprint_health",
  "sprint": "active",
  "filters": []
}
```

**Sample Markdown Response:**
```markdown
### Sprint Health
- **Commitment:** 25 points (12 tickets)
- **Delivered:** 18 points (8 tickets)
- **Delta:** -7 points remaining
- **Status:** 72% complete, 2 days remaining.
```

### Example 3: PRs awaiting review > 3 days
**User Query:** "Find PRs awaiting review for more than 3 days"

**JSON Payload (QueryPlan):**
```json
{
  "intent": "pr_review",
  "filters": [
    { "status": ["Awaiting Review"] }
  ],
  "time_range": {
    "start": "3 days ago"
  }
}
```

**Sample Markdown Response:**
```markdown
### PRs Awaiting Review (> 3 days)
- [PR-456](https://bitbucket.org/...) - "Add SQLite support" (Created: 2026-05-10)
- [PR-459](https://bitbucket.org/...) - "Refactor TUI traits" (Created: 2026-05-09)
```

## Testing with Mock LLM

For E2E tests, `crates/e2e/src/mock_llm.rs` provides a `MockLlmClient` that returns canned responses. This allows verifying the chat flow without hitting real LLM APIs.

The canned response shape mirrors what real LLMs return, ensuring the TUI rendering and history persistence logic is exercised correctly:

```rust
// In crates/e2e/src/mock_llm.rs
Ok(ChatCompletionResponse {
    message: Message::new("assistant", answer),
    finish_reason: Some("stop".to_owned()),
    tool_calls: None,
})
```

Rendering is verified in `crates/e2e/tests/scenarios.rs` via `e2e_chat_query_end_to_end`, which checks if the TUI frame contains the expected markdown output.
