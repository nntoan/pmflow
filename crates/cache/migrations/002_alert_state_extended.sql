-- Migration 002: Extend alert_state table with additional columns for T22
-- Adds status, acked_by, last_fired_at, payload_hash columns
-- Uses ALTER TABLE to preserve existing data

ALTER TABLE alert_state ADD COLUMN status TEXT NOT NULL DEFAULT 'active';
ALTER TABLE alert_state ADD COLUMN acked_by TEXT;
ALTER TABLE alert_state ADD COLUMN last_fired_at TEXT;
ALTER TABLE alert_state ADD COLUMN payload_hash TEXT;

CREATE INDEX IF NOT EXISTS idx_alert_state_status ON alert_state(status);
