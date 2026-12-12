-- Broker timezone intelligence: canonical IANA zone mapping, broker/server aliases,
-- and a review queue for report identities not yet in the verified catalogue.

ALTER TABLE broker_server_timezone_profiles
  ADD COLUMN IF NOT EXISTS iana_timezone TEXT;

CREATE TABLE IF NOT EXISTS broker_server_timezone_profile_aliases (
  id TEXT PRIMARY KEY,
  profile_id TEXT NOT NULL REFERENCES broker_server_timezone_profiles(id) ON DELETE CASCADE,
  platform TEXT NOT NULL CHECK (platform IN ('mt4','mt5','ctrader')),
  broker_key TEXT NOT NULL CHECK (length(trim(broker_key)) > 0),
  server_key TEXT NOT NULL CHECK (length(trim(server_key)) > 0),
  display_broker TEXT,
  display_server TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE(platform, broker_key, server_key),
  UNIQUE(profile_id, broker_key, server_key)
);

CREATE INDEX IF NOT EXISTS broker_server_timezone_alias_profile_idx
  ON broker_server_timezone_profile_aliases(profile_id);

CREATE TABLE IF NOT EXISTS broker_server_timezone_profile_candidates (
  platform TEXT NOT NULL CHECK (platform IN ('mt4','mt5','ctrader')),
  broker_key TEXT NOT NULL CHECK (length(trim(broker_key)) > 0),
  server_key TEXT NOT NULL CHECK (length(trim(server_key)) > 0),
  display_broker TEXT,
  display_server TEXT,
  first_seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  last_seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  report_count BIGINT NOT NULL DEFAULT 1 CHECK (report_count > 0),
  earliest_source_time TIMESTAMP,
  latest_source_time TIMESTAMP,
  PRIMARY KEY(platform, broker_key, server_key)
);

COMMENT ON TABLE broker_server_timezone_profile_aliases IS
  'Exact, reviewed alternate broker/server labels that resolve to a canonical verified timezone profile.';
COMMENT ON TABLE broker_server_timezone_profile_candidates IS
  'Non-sensitive broker/server identities observed in imports but not yet matched to a verified profile. No account identifiers or report contents are stored.';

-- Uses PostgreSQL's installed IANA tzdata to construct the exact local-clock
-- transition schedule required by timezone-intelligence. The transition
-- effective_at is expressed in the pre-change server-local clock, matching
-- OffsetSchedule semantics. We sample at six-hour intervals and binary-search
-- every detected offset change to one-second precision.
CREATE OR REPLACE FUNCTION build_broker_timezone_schedule(
  p_timezone TEXT,
  p_start_local TIMESTAMP,
  p_end_local TIMESTAMP
) RETURNS JSONB
LANGUAGE plpgsql
STABLE
AS $$
DECLARE
  v_start_utc TIMESTAMPTZ;
  v_end_utc TIMESTAMPTZ;
  v_cursor TIMESTAMPTZ;
  v_sample TIMESTAMPTZ;
  v_lo TIMESTAMPTZ;
  v_hi TIMESTAMPTZ;
  v_mid TIMESTAMPTZ;
  v_transition_utc TIMESTAMPTZ;
  v_transition_local TIMESTAMP;
  v_previous_offset INTEGER;
  v_current_offset INTEGER;
  v_mid_offset INTEGER;
  v_base_offset INTEGER;
  v_transitions JSONB := '[]'::JSONB;
  v_count INTEGER := 0;
BEGIN
  IF p_timezone IS NULL OR NOT EXISTS (
    SELECT 1 FROM pg_timezone_names WHERE name = p_timezone
  ) THEN
    RAISE EXCEPTION 'Unknown IANA timezone: %', p_timezone
      USING ERRCODE = '22023';
  END IF;
  IF p_start_local IS NULL OR p_end_local IS NULL OR p_end_local < p_start_local THEN
    RAISE EXCEPTION 'Invalid local timestamp range for timezone schedule'
      USING ERRCODE = '22023';
  END IF;

  v_start_utc := (p_start_local - INTERVAL '370 days') AT TIME ZONE 'UTC';
  v_end_utc := (p_end_local + INTERVAL '370 days') AT TIME ZONE 'UTC';

  SELECT ROUND(EXTRACT(EPOCH FROM (
    (v_start_utc AT TIME ZONE p_timezone) -
    (v_start_utc AT TIME ZONE 'UTC')
  )) / 60)::INTEGER INTO v_base_offset;

  v_previous_offset := v_base_offset;
  v_cursor := v_start_utc;

  WHILE v_cursor < v_end_utc LOOP
    v_sample := LEAST(v_cursor + INTERVAL '6 hours', v_end_utc);
    SELECT ROUND(EXTRACT(EPOCH FROM (
      (v_sample AT TIME ZONE p_timezone) -
      (v_sample AT TIME ZONE 'UTC')
    )) / 60)::INTEGER INTO v_current_offset;

    IF v_current_offset <> v_previous_offset THEN
      v_lo := v_cursor;
      v_hi := v_sample;
      WHILE v_hi - v_lo > INTERVAL '1 second' LOOP
        v_mid := v_lo + ((v_hi - v_lo) / 2);
        SELECT ROUND(EXTRACT(EPOCH FROM (
          (v_mid AT TIME ZONE p_timezone) -
          (v_mid AT TIME ZONE 'UTC')
        )) / 60)::INTEGER INTO v_mid_offset;
        IF v_mid_offset = v_previous_offset THEN
          v_lo := v_mid;
        ELSE
          v_hi := v_mid;
        END IF;
      END LOOP;

      v_transition_utc := v_hi;
      v_transition_local := (v_transition_utc AT TIME ZONE 'UTC')
        + make_interval(mins => v_previous_offset);
      v_transitions := v_transitions || jsonb_build_array(jsonb_build_object(
        'effective_at', TO_CHAR(v_transition_local, 'YYYY-MM-DD HH24:MI:SS'),
        'offset_minutes', v_current_offset
      ));
      v_count := v_count + 1;
      IF v_count > 64 THEN
        RAISE EXCEPTION 'Timezone schedule exceeds 64 transitions'
          USING ERRCODE = '22023';
      END IF;
    END IF;

    v_previous_offset := v_current_offset;
    v_cursor := v_sample;
  END LOOP;

  RETURN jsonb_build_object(
    'iana_timezone', p_timezone,
    'base_utc_offset_minutes', v_base_offset,
    'offset_transitions', v_transitions
  );
END;
$$;
