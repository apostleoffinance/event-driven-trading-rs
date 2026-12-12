-- Normalize placeholder Journal session values so they cannot shadow automatic DST-aware classification.
CREATE OR REPLACE FUNCTION journal_normalize_session_override(p_session TEXT)
RETURNS TEXT
LANGUAGE SQL
IMMUTABLE
AS $$
  SELECT CASE
    WHEN NULLIF(BTRIM(p_session), '') IS NULL THEN NULL
    WHEN LOWER(BTRIM(p_session)) IN ('unspecified', 'unclassified', 'not classified', 'unknown', 'n/a', 'na', 'none', 'null', '-') THEN NULL
    WHEN BTRIM(p_session) IN ('London/New York overlap', 'London / New York overlap') THEN 'Overlap'
    WHEN BTRIM(p_session) = 'Asia/Pacific' THEN 'Asia'
    ELSE BTRIM(p_session)
  END
$$;

COMMENT ON FUNCTION journal_normalize_session_override(TEXT) IS
  'Returns meaningful explicit session overrides; placeholder values are treated as absent so session intelligence classifies from opened_at.';

UPDATE journal_trades
SET session = NULL
WHERE session IS NOT NULL
  AND journal_normalize_session_override(session) IS NULL;
