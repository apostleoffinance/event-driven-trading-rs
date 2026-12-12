# EdgeNest Timezone Intelligence

## Purpose

The timezone-intelligence crate is the shared deterministic resolver for broker/server-local timestamps. It is independent of Journal, MT5, cTrader and other source adapters. Adapters preserve the original wall-clock value; the service resolves it to UTC only when an applicable offset schedule is available.

## Resolution contract

OffsetSchedule contains:
- base_utc_offset_minutes: the offset before the first transition.
- transitions: chronological server-local timestamps and the offset effective from each timestamp onward.

Offsets are integer minutes east of UTC. The service validates the complete schedule before resolving timestamps and returns the UTC instant, source-local value and applied offset.

The resolver rejects:
- repeated local times during a backward clock transition;
- nonexistent local times during a forward clock transition;
- malformed timestamps, offsets outside -12:00 to +14:00, too many transitions and unordered transitions.

A naive source timestamp in a repeated DST hour is inherently ambiguous unless the source provides additional disambiguating evidence. EdgeNest must not choose an occurrence heuristically.

## Persistence model

### broker_server_timezone_profiles

Platform-curated, versioned profiles keyed by platform, normalized broker identity and normalized server identity. Only records with verification_status='verified' and active=true are eligible for automatic lookup. The record carries evidence source/reference and version.

There is deliberately no ordinary-user API for creating a globally verified profile. The repository's broker verification architecture does not yet provide a dedicated platform authorization/approval authority. Until that authority exists, global catalog records must be provisioned through controlled database operations with independently reviewed broker evidence. An organization owner or ordinary user must never be able to self-certify a global broker profile.

### journal_account_timezone_profiles

Owner-scoped profiles are saved after the user explicitly confirms a schedule during a successful import. They are keyed by the Journal account plus exact platform, broker and server identity. They are reused for subsequent imports of that same source identity, not for another account or server.

A user-confirmed profile is not represented as a platform-verified broker fact. It is labelled user_confirmed, and its evidence/source is retained.

## MT5 JIMP behaviour

1. Preview extracts company and broker-server identity from the workbook.
2. It looks for an active verified catalog profile for the exact normalized identity.
3. If none exists, it looks for a previously user-confirmed profile scoped to the selected Journal account and exact server identity.
4. The preview returns the profile and source to the frontend. The UI pre-fills the offset and transition JSON; it identifies whether the profile is catalog-verified or previously user-confirmed.
5. If the user leaves a catalog-verified schedule unchanged, confirmation asks the backend to resolve it from the catalog rather than reclassifying it as a manual override.
6. Otherwise, the user-supplied schedule is validated and used. After a successful import, it is saved to the account profile table for later reuse.
7. The exact schedule and provenance are written into each imported trade's source metadata.

If the report does not contain both a company identity and broker-server identity, EdgeNest cannot safely bind a reusable profile. A user can still provide a schedule for that import, but it is not saved under an ambiguous identity.

## Profile key normalization

Current MT5 lookup uses trimmed, lowercase company and broker_server strings from the report. A future broker catalogue ingestion workflow should replace these display-string keys with canonical broker/server IDs while retaining aliases for historical report variants. Do not merge profiles merely because their display names look similar.

## Evidence and trust

Evidence sources should be broker-published server-time documentation, an authenticated terminal observation paired with a trustworthy UTC clock, or a reviewed historical sample with independent corroboration. A current terminal offset alone does not establish historical DST transitions. Profile changes must create a new version; deactivate the previous active version rather than rewriting its historical schedule.

## Automated IANA-backed resolution

Verified catalogue profiles may now be linked to an IANA timezone identifier. When
that field is present, the Journal import asks PostgreSQL's installed IANA tzdata
to build the historical offset schedule for the actual timestamp range in the
uploaded report. The generated schedule is passed through the same deterministic
resolver, including its repeated-hour and skipped-hour rejection rules. The
profile's stored offset schedule remains available for broker clocks that do
not follow a standard IANA zone.

The registry also supports exact, reviewed aliases. This is important because
the company/server strings printed in an MT5 or cTrader report may differ from
the broker's canonical catalogue identity. Aliases must be reviewed and must
point to an already verified canonical profile; fuzzy matching is not used.

Unknown broker/server identities are recorded in
`broker_server_timezone_profile_candidates`. This queue stores only platform,
broker/server labels, first/last seen times, report count and source timestamp
bounds. It does not store account identifiers, credentials, trade rows or
uploaded report contents. Operators can review repeated candidates and curate
a profile/alias when authoritative evidence is available.

### Curating a verified profile

A profile can use either:
- an explicit historical `base_utc_offset_minutes` plus `offset_transitions`; or
- an IANA `iana_timezone` such as `Europe/Athens`, when broker documentation
  establishes that the exact server follows that zone.

Do not infer the IANA zone from a broker's country, legal entity, hosting
location, company name, or a common GMT+2/GMT+3 convention. Demo and live
servers can use different clocks. A profile should be marked verified only
after the exact server identity and its historical clock policy are
independently corroborated. For non-IANA/custom clocks, curate the historical
schedule directly.

Operators can review newly observed identities with:

```sql
SELECT platform, display_broker, display_server, report_count,
       first_seen_at, last_seen_at, earliest_source_time, latest_source_time
FROM broker_server_timezone_profile_candidates
ORDER BY report_count DESC, last_seen_at DESC;
```

To create a verified IANA-backed profile, the operator must first establish
the exact server's timezone from broker-published or independently corroborated
evidence. The profile row should store the canonical broker/server key, a
positive profile version, the evidence source/reference, the IANA timezone,
and `verification_status='verified'`. Do not activate competing profiles for
the same canonical identity.

Example alias registration (replace IDs and labels only after review):

```sql
INSERT INTO broker_server_timezone_profile_aliases
  (id, profile_id, platform, broker_key, server_key, display_broker, display_server)
VALUES
  ('alias-id', 'verified-profile-id', 'mt5',
   'report company label', 'report server label',
   'Report Company Label', 'Report Server Label');
```

The IANA schedule builder uses PostgreSQL tzdata and generates transitions
across the report's timestamp range with a 370-day margin on both sides.
It samples the UTC timeline, binary-searches detected offset changes to
one-second precision, and fails closed if more than 64 transitions are needed.
The database/tzdata version is therefore part of the operational environment;
after a tzdata update, re-validate curated IANA profiles against broker
evidence and the expected historical behaviour.

## What can and cannot be automatic

An XLSX/CSV export contains broker-local timestamps but generally does not
contain the UTC instant or a trustworthy timezone identifier. Those timestamps
alone cannot reveal whether the broker used UTC+2, UTC+3, a fixed offset, or
which DST calendar it followed. The import can be fully automatic once an
exact verified broker/server profile or a previously confirmed account profile
exists. For a new, unknown server, EdgeNest must either obtain verified
broker evidence or ask for a one-time confirmation; guessing would silently
shift historical trades.

This service does not depend on MT5 Bridge connectivity. Bridge observations
may provide additional corroborating evidence in a future phase, but are not a
prerequisite for report imports.

## Operational limitations

- No TenTrade global profile is seeded by this change. No broker/server historical schedule is assumed or invented.
- The global catalog schema and lookup are implemented, but catalog curation is an operator-controlled process until platform authorization and approval authority are implemented.
- Live MT5 terminal offset detection is not required by this import workflow. The existing MT5 EA has server/UTC clock observations in its provider diagnostics, but authenticated observation ingestion remains a future corroboration path.
- Account-scoped reuse is available after the first successful user-confirmed import.
- cTrader/MT4 adapters can consume the same crate later; they are not silently assigned MT5 profiles.

## Verification

The crate includes unit tests for fixed offsets, historical transitions, repeated DST hours, skipped DST hours and transition ordering. Before merge/deploy, run:

- cargo fmt --all -- --check
- cargo check --workspace --all-targets --locked
- cargo test -p timezone-intelligence --locked
- cargo test -p journal-api --lib --locked
- frontend TypeScript/build checks
- isolated PostgreSQL migration and JIMP integration tests covering profile lookup, owner isolation, exact broker/server matching, reuse, catalog versioning and import rollback.

Do not seed or apply a global verified profile without reviewed evidence.
