# JIMP-005 — MT5 Journal import workflow

## Scope

Connect the canonical trade-import-engine MT5 Trade History XLSX adapter to the authenticated Journal API and Journal page.

This is a historical Journal import only. It does not create OMS orders, fills, broker connections, live execution authority, or automatic account links.

## Workflow

1. The signed-in user selects an active Journal account and uploads an .xlsx file.
2. The API validates the account owner, upload size/content type, XLSX signature, workbook limits, and MT5 report profile.
3. The engine extracts account metadata, Positions, Orders, Deals, Results, canonical trades, executions, provenance, and validation issues.
4. The API stores the canonical preview server-side for 30 minutes. The browser receives a preview ID, summary, positions, executions, and warnings; it cannot alter the staged source facts.
5. The user reviews the report account, destination account, trade/execution samples, warnings, and supplies a broker-confirmed timestamp offset schedule.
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
  "base_utc_offset_minutes": 180,
  "offset_transitions": [
    {
      "effective_at": "2026-10-25 03:00:00",
      "offset_minutes": 120
    }
  ],
  "acknowledged_warning_codes": ["account_identity_unlinked"]
}
~~~

effective_at is a broker-server-local timestamp at which the new offset takes effect. Transitions must be chronological. The base offset applies before the first transition. Offset values are minutes east of UTC.

The API rejects timestamps inside repeated or skipped daylight-saving clock intervals because a naive MT5 wall-clock timestamp cannot uniquely identify an instant there. The API does not infer a timezone from the user's browser, the broker name, or the current date.

## Persistence and idempotency

- journal_import_previews stores an owner/account-scoped canonical preview, SHA-256 fingerprint, expiry, status, and eventual batch reference.
- Confirmation reads only the server-staged JSON payload, not a client-supplied trade list.
- The preview row is selected FOR UPDATE; it can be confirmed once.
- journal_trades uses the existing unique source identity (journal_account_id, source_system, source_trade_id).
- journal_trade_executions uses the existing owner/account/source execution identity index.
- journal_trade_source_records retains position provenance.
- Trade, source-record, execution, batch, and preview-status writes commit together. A failure rolls back the complete confirmation.
- Re-importing the same report creates a new preview but skips existing source identities.

Position-level commission, swap, and complete deal-fee attribution must be present before confirmation. Unknown position fees are not silently converted to zero. Execution rows retain per-field fee-known flags in source metadata because the existing execution schema uses non-null numeric fee columns.

## Source timestamps

MT5 exports contain naive broker-server timestamps. The confirmation form therefore requires a base UTC offset and supports date-effective offset transitions. The chosen schedule is recorded in trade source metadata.

A fixed offset must not be used for a report spanning a server daylight-saving change. If the report contains a timestamp inside a repeated or skipped clock interval, confirmation is rejected for manual resolution rather than assigning an invented UTC instant.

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
