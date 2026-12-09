-- Preserve a minimal immutable record when an empty Journal account is permanently removed.
CREATE TABLE IF NOT EXISTS journal_account_lifecycle_events (
    id BIGSERIAL PRIMARY KEY,
    owner_id TEXT NOT NULL CHECK (length(trim(owner_id)) > 0),
    account_id TEXT NOT NULL CHECK (length(trim(account_id)) > 0),
    account_name TEXT NOT NULL CHECK (length(trim(account_name)) > 0),
    event_type TEXT NOT NULL CHECK (event_type IN ('PERMANENTLY_DELETED')),
    reason TEXT NOT NULL CHECK (length(trim(reason)) BETWEEN 1 AND 1000),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS journal_account_lifecycle_events_owner_time_idx
    ON journal_account_lifecycle_events(owner_id, created_at DESC);
