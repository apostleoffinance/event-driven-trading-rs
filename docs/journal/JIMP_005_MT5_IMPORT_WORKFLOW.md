# JIMP-005 — MT5 Journal import workflow

## Broker timezone resolution

The import workflow does not require MT5 Bridge connectivity. It resolves the
report's exact company/server identity against the shared broker timezone
catalogue, including reviewed aliases. A verified profile can use a curated
historical offset schedule or an IANA timezone identifier; for IANA profiles,
PostgreSQL tzdata generates the historical schedule for the report's timestamp
range. A previously confirmed profile is reused only for the same Journal
account, platform, broker and server.

When no profile matches, the report identity is recorded in the non-sensitive
broker/server candidate queue for operator review. The import must not infer
the timezone from the broker's country, the user's local timezone, a common
GMT offset convention, or the legal entity name. A first-time manual
confirmation remains a controlled fallback until the exact server has
independently verified timezone evidence. Once confirmed and successfully
imported, that account-scoped profile is reused on later imports.

## Scope

Connect the canonical trade-import-engine MT5 Trade History XLSX adapter to the authenticated Journal API and Journal page.

This is a historical Journal import only. It does not create OMS orders, fills, broker connections, live execution authority, or automatic account links.

## Workflow

1. The signed-in user selects an active Journal account and uploads an .xlsx file.
2. The API validates the account owner, upload size/content type, XLSX signature, workbook limits, and MT5 report profile.
3. The engine extracts account metadata, Positions, Orders, Deals, Results, canonical trades, executions, provenance, and validation issues.
4. The API stores the canonical preview server-side for 30 minutes. The browser receives a preview ID, summary, positions, executions, and warnings; it cannot alter the staged source facts.
5. The user reviews the report account, destination account, trade/execution samples and warnings. A matching verified or previously confirmed timezone profile is prefilled; otherwise the user supplies a broker-confirmed schedule.
6. The user explicitly confirms. The API locks and consumes the preview and persists trades, source records, executions, and the import batch in one database transaction.
7. Existing source identity indexes skip already-imported trades and executions. Reconfirming a consumed preview is rejected.

## Endpoints

### POST /api/v1/journal/import/mt5/preview?journal_account_id=<id>&file_name=<filename>

Authenticated raw XLSX body.

Headers:
- Content-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet
- X-File-Name: original filename

Limits:
- 10 MiB compressed upload.
- Existing engine XLSX ZIP expansion/entry/sheet/row/column limits also apply.
- At most 10,000 positions and 20,000 deal executions.

The original filename is passed as the file_name query parameter and sanitized server-side. The selected Journal account is explicit. The report's account number is displayed and compared with journal_accounts.external_account_id when one is configured; a mismatch or absent link becomes an acknowledgement warning. The report is never silently attached to a broker account.

### POST /api/v1/journal/import/mt5/confirm

JSON body:

~~~json
{
  "preview_id": "server-issued-preview-id",
  "base_utc_offset_minutes": null,
  "offset_transitions": [
    {
      "effective_at": "2026-10-25 03:00:00",
      "offset_minutes": 120
    }
  ],
  "acknowledged_warning_codes": ["account_identity_unlinked"]
}
~~~

When base_utc_offset_minutes is null, the API resolves the matching verified catalog profile or previously confirmed Journal-account profile. Otherwise, the supplied offset schedule is validated and used. effective_at is the broker-server-local transition boundary in the schedule contract. Transitions must be chronological. The base offset applies before the first transition. Offset values are minutes east of UTC.

The API rejects timestamps inside repeated or skipped daylight-saving clock intervals because a naive MT5 wall-clock timestamp cannot uniquely identify an instant there. The API does not infer a timezone from the user's browser or current date. It only applies an exact matching verified catalog profile or a previously user-confirmed account/server profile; it does not guess based on a broker name alone.

## Persistence and idempotency

- journal_import_previews stores an owner/account-scoped canonical preview, SHA-256 fingerprint, expiry, status, and eventual batch reference.
- Confirmation reads only the server-staged JSON payload, not a client-supplied trade list.
- The preview row is selected FOR UPDATE; it can be confirmed once.
- journal_trades uses the existing unique source identity (journal_account_id, source_system, source_trade_id).
- journal_trade_executions uses the existing owner/account/source execution identity index.
- journal_trade_source_records retains position provenance.
- Trade, source-record, execution, batch, and preview-status writes commit together. A failure rolls back the complete confirmation.
- Re-importing the same report creates a new preview but skips existing source identities.
- If the confirmation response is lost after the transaction commits, replaying the same confirmed preview returns the original completed batch result; it does not create a second batch or insert additional records.
- Concurrent confirmations of the same preview serialize on the preview row lock. Concurrent uploads of the same source identities are additionally protected by the source-identity unique indexes.

Position-level commission, swap, and complete deal-fee attribution must be present before confirmation. Unknown position fees are not silently converted to zero. Execution rows retain per-field fee-known flags in source metadata because the existing execution schema uses non-null numeric fee columns.


## Import integrity and recovery

MT5 confirmation persists trades, source-position records, executions, timezone
profile, batch reconciliation and preview consumption in one PostgreSQL
transaction. An exception before commit rolls back the entire confirmation;
the pending preview can be retried until its expiry. If the commit succeeds
but the HTTP response is lost, the same confirmation request replays the
completed batch result from its existing import-batch reconciliation record.
A new preview of the same workbook remains safe because source trade and deal
execution identities are protected by unique constraints and conflict-safe
inserts.

The shared execution reconstruction service serializes each owner/account/
source/position with a PostgreSQL advisory transaction lock, locks the source
execution rows, and creates the Journal trade plus execution links atomically.
A retry returns the already-linked trade. Partial or inconsistent linkage is
reported as a conflict rather than silently repaired. Reconstruction uses
weighted entry/exit prices, supports multiple entry lots and partial exits,
rejects over-closing, and only reports net P&L when source fee completeness is
known.

## cTrader read-only history import

The isolated demo-only cTrader adapter now requests historical deals through
Spotware's `ProtoOADealListReq`, partitions oversized time windows when the
API reports `hasMore`, and emits a complete normalized execution event only
after every window succeeds. cTrader execution timestamps are already UTC;
the adapter does not apply MT5 broker-local timezone conversion. Volume and
money scaling use the documented cTrader protocol representations, and
optional fee presence is preserved in execution source metadata.

The host passes the complete demo event, its authenticated HTTP client and
EdgeNest bearer token to `submit_execution_history`. The helper calls the
existing authenticated `POST /api/v1/journal/executions/import` endpoint with
`source_system=ctrader`, then reconstructs each distinct source position via
`POST /api/v1/journal/executions/reconstruct`. Both endpoints use
source-identity deduplication and transactional position reconstruction.
Live-account access, trading scope, OAuth token storage and broker-authenticated
end-to-end tests remain outside this adapter slice; an authorised demo account
and host-side secure token persistence are prerequisites for a live handshake.

## Source timestamps and shared timezone intelligence

MT5 exports contain naive broker-server timestamps. Timestamp resolution is performed by the shared timezone-intelligence crate rather than a private JIMP-only offset implementation.

The preview identifies the report company and broker-server string and looks up, in order:
1. an active platform-verified broker/server catalog profile;
2. a previously user-confirmed profile scoped to the selected Journal account and exact broker/server identity.

When a profile is found, the preview returns its base offset, historical transitions and provenance, and the Journal UI pre-fills the configuration. If no profile exists, the user supplies a broker-confirmed base offset and transitions. After a successful import, that schedule is saved against the Journal account and exact source identity for subsequent imports.

Catalog profiles are versioned and only records marked verified and active are eligible for automatic use. Ordinary users cannot create globally verified profiles. Until the platform has a dedicated broker-registry approval authority, catalog curation is an operator-controlled database process with independently reviewed evidence. The user-approved operational assumption for Evalanch Ltd. / TenTrade-Server is stored separately as fixed UTC+03:00 with no DST transitions. Its provenance explicitly records that this is user-authorized and not independent broker confirmation.

The selected schedule and its provenance are recorded in each imported trade's source metadata. A fixed offset must not be used for a report spanning a server daylight-saving change. If the report contains a timestamp inside a repeated or skipped clock interval, confirmation is rejected rather than assigning an invented UTC instant. See docs/TIMEZONE_INTELLIGENCE.md for the shared service contract, trust model and operational limits.

## Fixture evidence

The two original TenTrade XLSX workbooks were inspected directly:

| Workbook | Positions | Extracted deal rows | Position net P&L sum | MT5 Results total net profit |
|---|---:|---:|---:|---:|
| TenTrade workbook A | 42 | 91 deal rows in section | Reconciled exactly | Reconciled exactly |
| TenTrade workbook B | 7 | 20 deal rows in section | Reconciled exactly | Reconciled exactly |

A workbook-level independent check of the position/deal association rules found no unlinked or ambiguous deal associations in these two fixtures and reconciled the position net P&L sums exactly. This is not a substitute for running the Rust adapter and database integration tests.

## Verification still required before merge/deploy

- Regenerate Cargo.lock with the new workspace dependency.
- Run cargo fmt --all -- --check.
- Run cargo check --workspace --all-targets.
- Run cargo test --workspace.
- Run frontend TypeScript/build checks.
- Run the actual Rust trade-import-engine against both original XLSX fixtures (without committing account-identifying fixture files).
- Run API/database integration tests for ownership isolation, expiry, warning acknowledgement, atomic rollback, duplicate re-import, and concurrent confirmation.
- Verify the Render migration and API deployment, then the Cloudflare frontend deployment.

Do not enable production use until these checks pass.
