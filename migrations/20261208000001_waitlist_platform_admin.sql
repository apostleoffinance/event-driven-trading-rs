-- Level 1/2: durable early-access intake and separate platform administration.
CREATE TABLE IF NOT EXISTS waitlist_applications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    full_name TEXT NOT NULL CHECK (length(trim(full_name)) BETWEEN 1 AND 120),
    email TEXT NOT NULL CHECK (length(email) BETWEEN 5 AND 254),
    phone TEXT CHECK (phone IS NULL OR length(phone) <= 32),
    telegram_id TEXT CHECK (telegram_id IS NULL OR length(telegram_id) <= 64),
    country TEXT CHECK (country IS NULL OR length(country) <= 100),
    primary_market TEXT CHECK (primary_market IS NULL OR primary_market IN ('Forex','Crypto','Commodities','Indices','Multi-market')),
    referral_code TEXT CHECK (referral_code IS NULL OR length(referral_code) <= 64),
    consented_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    status TEXT NOT NULL DEFAULT 'PENDING' CHECK (status IN ('PENDING','APPROVED','REJECTED')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    reviewed_at TIMESTAMPTZ,
    reviewed_by TEXT REFERENCES identity_users(id) ON DELETE RESTRICT,
    decision_reason TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS uq_waitlist_applications_email ON waitlist_applications (lower(email));
CREATE INDEX IF NOT EXISTS idx_waitlist_applications_status_created ON waitlist_applications(status, created_at DESC);

-- Platform grants are intentionally separate from tenant OWNER/ADMIN roles.
CREATE TABLE IF NOT EXISTS platform_admin_grants (
    user_id TEXT PRIMARY KEY REFERENCES identity_users(id) ON DELETE RESTRICT,
    granted_by TEXT REFERENCES identity_users(id) ON DELETE RESTRICT,
    grant_reason TEXT NOT NULL CHECK (length(trim(grant_reason)) BETWEEN 3 AND 500),
    granted_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    revoked_by TEXT REFERENCES identity_users(id) ON DELETE RESTRICT,
    revoked_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_platform_admin_grants_active ON platform_admin_grants(user_id) WHERE revoked_at IS NULL;

CREATE TABLE IF NOT EXISTS waitlist_admin_events (
    id BIGSERIAL PRIMARY KEY,
    application_id UUID NOT NULL REFERENCES waitlist_applications(id) ON DELETE RESTRICT,
    actor_user_id TEXT NOT NULL REFERENCES identity_users(id) ON DELETE RESTRICT,
    event_type TEXT NOT NULL CHECK (event_type IN ('APPLICATION_APPROVED','APPLICATION_REJECTED')),
    previous_status TEXT NOT NULL,
    new_status TEXT NOT NULL,
    reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_waitlist_admin_events_application ON waitlist_admin_events(application_id, created_at DESC);

CREATE OR REPLACE FUNCTION prevent_waitlist_admin_event_mutation()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'waitlist administrative audit events are append-only';
END;
$$;
DROP TRIGGER IF EXISTS trg_waitlist_admin_events_immutable ON waitlist_admin_events;
CREATE TRIGGER trg_waitlist_admin_events_immutable
BEFORE UPDATE OR DELETE ON waitlist_admin_events
FOR EACH ROW EXECUTE FUNCTION prevent_waitlist_admin_event_mutation();

COMMENT ON TABLE waitlist_applications IS 'Public EdgeNest early-access applications; no trading account or user is provisioned by submission.';
COMMENT ON TABLE platform_admin_grants IS 'Platform-wide staff permissions, separate from tenant organization roles.';
COMMENT ON TABLE waitlist_admin_events IS 'Append-only record of platform staff waitlist decisions.';

DROP TRIGGER IF EXISTS trg_waitlist_admin_events_no_truncate ON waitlist_admin_events;
CREATE TRIGGER trg_waitlist_admin_events_no_truncate
BEFORE TRUNCATE ON waitlist_admin_events
FOR EACH STATEMENT EXECUTE FUNCTION prevent_waitlist_admin_event_mutation();

-- Keep the restricted API runtime principal least-privileged on the new tables.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'edgenest_runtime') THEN
        EXECUTE 'REVOKE ALL PRIVILEGES ON waitlist_applications, platform_admin_grants, waitlist_admin_events FROM edgenest_runtime';
        EXECUTE 'GRANT SELECT, INSERT, UPDATE ON waitlist_applications TO edgenest_runtime';
        EXECUTE 'GRANT SELECT ON platform_admin_grants TO edgenest_runtime';
        EXECUTE 'GRANT SELECT, INSERT ON waitlist_admin_events TO edgenest_runtime';
        EXECUTE 'REVOKE ALL PRIVILEGES ON SEQUENCE waitlist_admin_events_id_seq FROM edgenest_runtime';
        EXECUTE 'GRANT USAGE, SELECT ON SEQUENCE waitlist_admin_events_id_seq TO edgenest_runtime';
    END IF;
END;
$$;
