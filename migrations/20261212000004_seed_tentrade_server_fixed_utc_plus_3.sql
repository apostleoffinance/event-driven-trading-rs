-- Seed the exact MT5 identity extracted from the user's TenTrade report.
--
-- IMPORTANT TRUST PROVENANCE:
-- The user explicitly approved treating TenTrade-Server as permanently UTC+03:00.
-- This is a user-authorized operational assumption, NOT an independently verified
-- statement from Evalanch/TenTrade. Keep the provenance explicit in the catalogue.
--
-- Etc/GMT-3 is the IANA fixed-offset zone for UTC+03:00 (the Etc/GMT signs
-- are intentionally reversed by the IANA convention). No DST transitions apply.

INSERT INTO broker_server_timezone_profiles (
  id,
  platform,
  broker_key,
  server_key,
  display_broker,
  display_server,
  base_utc_offset_minutes,
  offset_transitions,
  verification_status,
  evidence_source,
  evidence_reference,
  profile_version,
  iana_timezone,
  active
)
VALUES (
  'profile_mt5_evalanch_tentrade_server_utc_plus_3_v1',
  'mt5',
  'evalanch ltd.',
  'tentrade-server',
  'Evalanch Ltd.',
  'TenTrade-Server',
  180,
  '[]'::jsonb,
  'verified',
  'user_confirmed_operational_assumption',
  'User explicitly approved treating the exact report identity Evalanch Ltd. / TenTrade-Server as permanently UTC+03:00 on 2026-12-12. This is an operational assumption authorized by the user; it is not independent broker confirmation.',
  1,
  'Etc/GMT-3',
  TRUE
)
ON CONFLICT (platform, broker_key, server_key, profile_version)
DO UPDATE SET
  display_broker = EXCLUDED.display_broker,
  display_server = EXCLUDED.display_server,
  base_utc_offset_minutes = EXCLUDED.base_utc_offset_minutes,
  offset_transitions = EXCLUDED.offset_transitions,
  verification_status = EXCLUDED.verification_status,
  evidence_source = EXCLUDED.evidence_source,
  evidence_reference = EXCLUDED.evidence_reference,
  iana_timezone = EXCLUDED.iana_timezone,
  active = TRUE,
  updated_at = NOW();

-- The identity is now represented by the explicit user-approved catalogue
-- profile, so remove only its aggregate candidate-review entry.
DELETE FROM broker_server_timezone_profile_candidates
WHERE platform = 'mt5'
  AND broker_key = 'evalanch ltd.'
  AND server_key = 'tentrade-server';
