-- Migration 001: Initial schema for pmflow cache
-- All timestamps stored as TEXT in ISO 8601 format (UTC)

CREATE TABLE IF NOT EXISTS issues (
    key TEXT PRIMARY KEY,
    project_key TEXT NOT NULL,
    summary TEXT,
    status TEXT,
    assignee TEXT,
    sprint_id INTEGER,
    story_points REAL,
    original_estimate_hours REAL,
    time_spent_hours REAL,
    severity TEXT,
    issue_type TEXT,
    created_at TEXT,
    updated_at TEXT,
    raw_json TEXT NOT NULL,
    fetched_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_issues_project ON issues(project_key);
CREATE INDEX IF NOT EXISTS idx_issues_sprint ON issues(sprint_id);
CREATE INDEX IF NOT EXISTS idx_issues_status ON issues(status);
CREATE INDEX IF NOT EXISTS idx_issues_updated ON issues(updated_at);

CREATE TABLE IF NOT EXISTS sprints (
    id INTEGER PRIMARY KEY,
    board_id INTEGER NOT NULL,
    project_key TEXT NOT NULL,
    name TEXT,
    state TEXT,
    start_date TEXT,
    end_date TEXT,
    complete_date TEXT,
    fetched_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sprints_project ON sprints(project_key);
CREATE INDEX IF NOT EXISTS idx_sprints_state ON sprints(state);

CREATE TABLE IF NOT EXISTS sprint_membership_history (
    sprint_id INTEGER NOT NULL,
    issue_key TEXT NOT NULL,
    added_at TEXT NOT NULL,
    removed_at TEXT,
    PRIMARY KEY (sprint_id, issue_key, added_at)
);

CREATE TABLE IF NOT EXISTS worklogs (
    id INTEGER PRIMARY KEY,
    issue_key TEXT NOT NULL,
    author TEXT,
    started TEXT,
    time_spent_hours REAL,
    source TEXT NOT NULL CHECK(source IN ('tempo', 'jira')),
    fetched_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_worklogs_issue ON worklogs(issue_key);

CREATE TABLE IF NOT EXISTS pull_requests (
    id TEXT PRIMARY KEY,
    repo TEXT NOT NULL,
    title TEXT,
    state TEXT,
    author TEXT,
    source_branch TEXT,
    target_branch TEXT,
    created_at TEXT,
    updated_at TEXT,
    raw_json TEXT NOT NULL,
    fetched_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_prs_repo ON pull_requests(repo);
CREATE INDEX IF NOT EXISTS idx_prs_state ON pull_requests(state);
CREATE INDEX IF NOT EXISTS idx_prs_updated ON pull_requests(updated_at);

CREATE TABLE IF NOT EXISTS pr_jira_links (
    pr_id TEXT NOT NULL,
    ticket_key TEXT NOT NULL,
    source TEXT NOT NULL CHECK(source IN ('branch', 'smart_commit', 'manual')),
    confidence REAL NOT NULL,
    PRIMARY KEY (pr_id, ticket_key)
);

CREATE INDEX IF NOT EXISTS idx_pr_links_ticket ON pr_jira_links(ticket_key);

CREATE TABLE IF NOT EXISTS confluence_pages (
    id TEXT PRIMARY KEY,
    space_key TEXT,
    title TEXT,
    body_storage TEXT,
    version INTEGER,
    updated_at TEXT,
    fetched_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_pages_space ON confluence_pages(space_key);

CREATE TABLE IF NOT EXISTS chat_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    role TEXT NOT NULL CHECK(role IN ('user', 'assistant', 'system', 'tool')),
    content TEXT NOT NULL,
    tokens INTEGER,
    ts TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_chat_session ON chat_messages(session_id);

CREATE TABLE IF NOT EXISTS notification_log (
    rule_id TEXT NOT NULL,
    ticket_key TEXT NOT NULL,
    channel TEXT NOT NULL,
    fired_at TEXT NOT NULL,
    payload_hash TEXT NOT NULL,
    PRIMARY KEY (rule_id, ticket_key, channel, fired_at)
);

CREATE INDEX IF NOT EXISTS idx_notif_recent ON notification_log(rule_id, ticket_key, fired_at);

CREATE TABLE IF NOT EXISTS alert_state (
    rule_id TEXT NOT NULL,
    ticket_key TEXT NOT NULL,
    snooze_until TEXT,
    ack_at TEXT,
    PRIMARY KEY (rule_id, ticket_key)
);

CREATE TABLE IF NOT EXISTS custom_field_map (
    project_key TEXT NOT NULL,
    logical_name TEXT NOT NULL,
    jira_field_id TEXT NOT NULL,
    fetched_at TEXT NOT NULL,
    PRIMARY KEY (project_key, logical_name)
);

CREATE TABLE IF NOT EXISTS schema_meta (
    k TEXT PRIMARY KEY,
    v TEXT
);

INSERT OR IGNORE INTO schema_meta (k, v) VALUES ('schema_version', '1');
