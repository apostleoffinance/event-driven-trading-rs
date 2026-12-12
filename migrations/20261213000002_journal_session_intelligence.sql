-- Per-owner Journal display timezone and configurable, DST-aware market-session windows.
CREATE TABLE IF NOT EXISTS journal_session_preferences (
    owner_id TEXT PRIMARY KEY,
    display_timezone TEXT NOT NULL DEFAULT 'Africa/Lagos',
    session_windows JSONB NOT NULL DEFAULT '{
      "asia": {"timezone":"Asia/Tokyo","start":"09:00","end":"18:00"},
      "london": {"timezone":"Europe/London","start":"08:00","end":"17:00"},
      "new_york": {"timezone":"America/New_York","start":"08:00","end":"17:00"}
    }'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE journal_session_preferences IS
  'Owner-scoped Journal display timezone and market-local session windows. Session windows use IANA zones so PostgreSQL tzdata applies DST rules.';

CREATE OR REPLACE FUNCTION journal_classify_session(
    p_opened_at TIMESTAMPTZ,
    p_windows JSONB
) RETURNS TEXT
LANGUAGE plpgsql
STABLE
AS $$
DECLARE
    v_asia_zone TEXT;
    v_london_zone TEXT;
    v_new_york_zone TEXT;
    v_asia_start TIME;
    v_asia_end TIME;
    v_london_start TIME;
    v_london_end TIME;
    v_new_york_start TIME;
    v_new_york_end TIME;
    v_asia_local TIME;
    v_london_local TIME;
    v_new_york_local TIME;
    v_asia_open BOOLEAN;
    v_london_open BOOLEAN;
    v_new_york_open BOOLEAN;
BEGIN
    IF p_opened_at IS NULL OR p_windows IS NULL OR jsonb_typeof(p_windows) IS DISTINCT FROM 'object' THEN
        RETURN 'Unclassified';
    END IF;

    -- Parse user-configurable values inside the guarded block so malformed
    -- JSON/time values are caught by the fail-closed exception handler.
    v_asia_zone := p_windows #>> '{asia,timezone}';
    v_london_zone := p_windows #>> '{london,timezone}';
    v_new_york_zone := p_windows #>> '{new_york,timezone}';
    v_asia_start := (p_windows #>> '{asia,start}')::TIME;
    v_asia_end := (p_windows #>> '{asia,end}')::TIME;
    v_london_start := (p_windows #>> '{london,start}')::TIME;
    v_london_end := (p_windows #>> '{london,end}')::TIME;
    v_new_york_start := (p_windows #>> '{new_york,start}')::TIME;
    v_new_york_end := (p_windows #>> '{new_york,end}')::TIME;

    IF v_asia_zone IS NULL OR v_london_zone IS NULL OR v_new_york_zone IS NULL
       OR NOT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = v_asia_zone)
       OR NOT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = v_london_zone)
       OR NOT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = v_new_york_zone)
       OR v_asia_start IS NULL OR v_asia_end IS NULL OR v_asia_start >= v_asia_end
       OR v_london_start IS NULL OR v_london_end IS NULL OR v_london_start >= v_london_end
       OR v_new_york_start IS NULL OR v_new_york_end IS NULL OR v_new_york_start >= v_new_york_end THEN
        RETURN 'Unclassified';
    END IF;

    -- Convert the UTC instant into each market's own IANA timezone. PostgreSQL
    -- tzdata handles historical and future DST transitions for each market.
    v_asia_local := (p_opened_at AT TIME ZONE v_asia_zone)::TIME;
    v_london_local := (p_opened_at AT TIME ZONE v_london_zone)::TIME;
    v_new_york_local := (p_opened_at AT TIME ZONE v_new_york_zone)::TIME;

    v_asia_open := v_asia_local >= v_asia_start AND v_asia_local < v_asia_end;
    v_london_open := v_london_local >= v_london_start AND v_london_local < v_london_end;
    v_new_york_open := v_new_york_local >= v_new_york_start AND v_new_york_local < v_new_york_end;

    IF (v_asia_open AND v_london_open)
       OR (v_london_open AND v_new_york_open)
       OR (v_asia_open AND v_new_york_open) THEN
        RETURN 'Overlap';
    ELSIF v_london_open THEN
        RETURN 'London';
    ELSIF v_new_york_open THEN
        RETURN 'New York';
    ELSIF v_asia_open THEN
        RETURN 'Asia';
    END IF;

    RETURN 'Unclassified';
EXCEPTION
    WHEN OTHERS THEN
        -- Invalid/missing settings must never cause a guessed session.
        RETURN 'Unclassified';
END;
$$;


-- Earlier Journal releases populated the session column automatically using the
-- fixed London/New York classifier (including the catch-all Asia/Pacific label).
-- Those values are not genuine manual overrides. Clear only the known legacy
-- classifier outputs so analytics can re-evaluate them under the new IANA rules.
-- Preserve explicit CSV session values when the original row included one.
UPDATE journal_trades
SET session = NULL
WHERE session IN ('London/New York overlap', 'London', 'New York', 'Asia/Pacific')
  AND NOT (
    source_metadata ? 'csv_row'
    AND (
      (source_metadata->'csv_row') ? 'session'
      OR (source_metadata->'csv_row') ? 'trading_session'
    )
    AND NULLIF(BTRIM(COALESCE(
      source_metadata->'csv_row'->>'session',
      source_metadata->'csv_row'->>'trading_session'
    )), '') IS NOT NULL
  );

COMMENT ON FUNCTION journal_classify_session(TIMESTAMPTZ, JSONB) IS
  'Classifies a UTC entry instant using configurable market-local IANA session windows. any simultaneous market-session overlap takes precedence; invalid inputs fail closed to Unclassified.';
