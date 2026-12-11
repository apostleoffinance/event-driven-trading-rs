-- JIMP-005: server-side, owner-scoped import previews.
-- A preview is immutable and short-lived; confirmation consumes it exactly once.
BEGIN;

CREATE TABLE IF NOT EXISTS journal_import_previews (
  id TEXT PRIMARY KEY,
  owner_id TEXT NOT NULL CHECK (length(trim(owner_id)) > 0),
  journal_account_id TEXT NOT NULL,
  source_system TEXT NOT NULL CHECK (length(trim(source_system)) > 0),
  source_file_sha256 TEXT NOT NULL CHECK (source_file_sha256 ~ '^[a-f0-9]{64}$'),
  source_file_name TEXT,
  status TEXT NOT NULL DEFAULT 'pending'
    CHECK (status IN ('pending','confirmed','cancelled','expired')),
  preview_payload JSONB NOT NULL CHECK (jsonb_typeof(preview_payload) = 'object'),
  import_batch_id TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  expires_at TIMESTAMPTZ NOT NULL,
  confirmed_at TIMESTAMPTZ,
  UNIQUE (owner_id, id),
  FOREIGN KEY (owner_id, journal_account_id)
    REFERENCES journal_accounts(owner_id, id),
  FOREIGN KEY (owner_id, import_batch_id)
    REFERENCES journal_import_batches(owner_id, id),
  CHECK (expires_at > created_at),
  CHECK ((status = 'confirmed') = (confirmed_at IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS journal_import_previews_owner_pending_idx
  ON journal_import_previews(owner_id, expires_at)
  WHERE status = 'pending';

CREATE INDEX IF NOT EXISTS journal_import_previews_account_created_idx
  ON journal_import_previews(owner_id, journal_account_id, created_at DESC);

COMMENT ON TABLE journal_import_previews IS
  'Short-lived owner-scoped canonical import previews. Confirmation reads the server-staged payload; clients cannot alter the imported source facts.';

COMMIT;
