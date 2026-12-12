-- Shared broker/server timezone intelligence and owner-scoped verified account profiles.
-- Intentionally transactional: no explicit BEGIN/COMMIT is required.

CREATE TABLE IF NOT EXISTS broker_server_timezone_profiles (
  id TEXT PRIMARY KEY,
  platform TEXT NOT NULL CHECK (platform IN ('mt4','mt5','ctrader')),
  broker_key TEXT NOT NULL CHECK (length(trim(broker_key)) > 0),
  server_key TEXT NOT NULL CHECK (length(trim(server_key)) > 0),
  display_broker TEXT NOT NULL,
  display_server TEXT NOT NULL,
  base_utc_offset_minutes INTEGER NOT NULL CHECK (base_utc_offset_minutes BETWEEN -720 AND 840),
  offset_transitions JSONB NOT NULL DEFAULT '[]'::jsonb
    CHECK (jsonb_typeof(offset_transitions) = 'array'),
  verification_status TEXT NOT NULL DEFAULT 'unverified'
    CHECK (verification_status IN ('unverified','verified','deprecated')),
  evidence_source TEXT NOT NULL CHECK (length(trim(evidence_source)) > 0),
  evidence_reference TEXT,
  profile_version INTEGER NOT NULL CHECK (profile_version > 0),
  effective_from TIMESTAMPTZ,
  effective_until TIMESTAMPTZ,
  active BOOLEAN NOT NULL DEFAULT TRUE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  CHECK (effective_until IS NULL OR effective_from IS NULL OR effective_until > effective_from),
  UNIQUE(platform, broker_key, server_key, profile_version)
);

CREATE UNIQUE INDEX IF NOT EXISTS broker_server_timezone_profiles_active_idx
  ON broker_server_timezone_profiles(platform, broker_key, server_key)
  WHERE active = TRUE;

CREATE TABLE IF NOT EXISTS journal_account_timezone_profiles (
  owner_id TEXT NOT NULL CHECK (length(trim(owner_id)) > 0),
  journal_account_id TEXT NOT NULL,
  platform TEXT NOT NULL CHECK (platform IN ('mt4','mt5','ctrader')),
  broker_key TEXT NOT NULL CHECK (length(trim(broker_key)) > 0),
  server_key TEXT NOT NULL CHECK (length(trim(server_key)) > 0),
  broker_display TEXT,
  server_display TEXT,
  base_utc_offset_minutes INTEGER NOT NULL CHECK (base_utc_offset_minutes BETWEEN -720 AND 840),
  offset_transitions JSONB NOT NULL DEFAULT '[]'::jsonb
    CHECK (jsonb_typeof(offset_transitions) = 'array'),
  profile_source TEXT NOT NULL CHECK (profile_source IN ('catalog_verified','terminal_detected','user_confirmed')),
  catalog_profile_id TEXT REFERENCES broker_server_timezone_profiles(id),
  catalog_profile_version INTEGER,
  evidence_reference TEXT,
  verified_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  PRIMARY KEY(owner_id, journal_account_id, platform, broker_key, server_key),
  FOREIGN KEY(owner_id, journal_account_id)
    REFERENCES journal_accounts(owner_id, id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS journal_account_timezone_profiles_lookup_idx
  ON journal_account_timezone_profiles(owner_id, journal_account_id, platform, broker_key, server_key);

COMMENT ON TABLE broker_server_timezone_profiles IS
  'Platform-curated, versioned timezone schedules for exact broker/server identities. Only verified profiles may be applied automatically.';
COMMENT ON TABLE journal_account_timezone_profiles IS
  'Owner-scoped timezone schedules explicitly confirmed or detected for a Journal account and exact broker/server identity. Contains no broker credentials.';
