# EdgeNest cTrader Python connector (demo, read-only)

This isolated package implements the first cTrader Open API transport slice. It uses Spotware's official `ctrader-open-api` Python SDK (Twisted TCP) behind a narrow adapter; Rust remains authoritative for canonical platform state.

## Implemented in this slice

- Fail-closed demo-only configuration.
- OAuth authorisation URL using the **accounts** (view-only) scope, random state generation/constant-time state comparison, authorisation-code exchange and refresh-token rotation.
- In-memory token lifecycle coordinator. The host must persist tokens in an encrypted secret store; this package deliberately does not write tokens to disk.
- Official SDK demo connection, application authentication, authorised-account-list verification and selected-account authentication (including an explicit live-account rejection).
- Read-only request helpers for account metadata, symbol listing, historical trendbars, spot quote subscription and live trendbar subscription.
- Decimal-safe conversion for cTrader's 1e-5 scaled prices and relative OHLC trendbar values.
- Read-only account balance and symbol metadata normalisers that preserve precision and refuse to infer missing money precision.
- Versioned, demo-scoped read-only event envelope and normalised callbacks for account snapshots, symbol catalogues, quotes and historical candles.
- Conservative per-connection request rate limiters (40 normal / 4 historical requests per second, below Spotware's documented maxima).
- Deterministic tests for configuration, OAuth exchange/refresh, decimal conversion, quote validation, event envelopes and rate limiting.

## Install and test

```bash
python -m venv .venv
source .venv/bin/activate
python -m pip install -e ".[test]"
pytest
```

Install the pinned official SDK extra for a real transport session:

```bash
python -m pip install -e ".[ctrader-sdk,test]"
```

The SDK dependency family is pinned to the package's published dependency set (ctrader-open-api 0.9.2, Twisted 24.3.0, protobuf 3.20.1 and pyOpenSSL 24.1.0). Re-run dependency vulnerability and compatibility checks before deployment or upgrading pins.

## Required runtime configuration

- `CTRADER_ENV=demo`
- `CTRADER_CLIENT_ID`
- `CTRADER_REDIRECT_URI`
- Client secret and OAuth tokens supplied by the host's secret manager at runtime (never frontend or source control).
- A Spotware-approved application and a demo account authorised with `scope=accounts`.

The account scope is view-only. Do not request the `trading` scope for this connector.

## Read-only Journal deal-history import

The demo session can also retrieve historical deals through Spotware's
`ProtoOADealListReq`. After account authorisation:

1. Call `request_symbols()` and wait for the instrument catalogue.
2. Call `request_account_snapshot()` so the adapter records the account's
   explicit `moneyDigits` precision.
3. Call `request_deal_history(from_ms, to_ms)` with a bounded UTC Unix-ms
   range. Oversized ranges are recursively partitioned when Spotware reports
   `hasMore`; the adapter emits one complete history event only after every
   partition succeeds.
4. Accept only a `journal.execution_history` event whose payload has
   `complete=true`. The adapter rejects missing symbol metadata, malformed
   identities, duplicate deal IDs and unsupported side values.
5. Call `submit_execution_history(http_client, api_base_url, bearer_token,
   journal_account_id, event, authorised_ctid_account_id)`. It sends the
   normalized batch with the user's EdgeNest bearer token to
   `POST /api/v1/journal/executions/import`, then invokes
   `POST /api/v1/journal/executions/reconstruct` once for each distinct
   `source_position_id`.
6. The host supplies its authenticated HTTP client and securely managed bearer
   token. The helper does not store or log credentials. Repeating the operation
   is safe: source execution IDs are deduplicated and reconstruction returns
   the already-linked Journal trade on retry.

The adapter uses cTrader's execution timestamp as UTC and volume in the
protocol's hundredths-of-unit representation. Money values are scaled using
the deal's `moneyDigits` or the authenticated account's reported precision.
The selected Journal account must use the same deposit currency as the
cTrader account; the adapter does not infer asset-ID-to-currency mappings or
perform cross-currency conversion. Verify that match before submitting the
execution batch.
Optional fee presence is retained in `source_metadata.source_fee_fields_known`;
unknown fees are never silently presented as complete net P&L. No FX conversion
or contract multiplier is inferred.

The current integration emits complete normalized history events to the host
callback; the host remains responsible for securely forwarding them to the
authenticated Journal API. OAuth token persistence and an authorised demo
account are still required for a real broker handshake. This adapter does not
enable live accounts or trading scope.

## Safety boundary

- The transport always connects to Spotware's demo endpoint.
- The OAuth helper requests view-only account scope.
- No order request message classes are imported or exposed.
- Account identity is checked against the account IDs returned for the OAuth token.
- Error callbacks emit generic codes and never stringify potentially sensitive SDK failures.
- No strategy logic, risk decision or execution authority is implemented here.
- Rust remains authoritative for persistence, risk, OMS and reconciliation.

## Known integration boundary / remaining prerequisites

- A real authenticated handshake requires the approved cTrader app's client ID/secret, configured redirect URI and a user-authorised demo account. These credentials must be injected by the operator; no secrets are committed.
- The host application must own OAuth state/session storage and encrypted token persistence. The in-memory manager handles expiry/rotation but does not replace a durable secret store.
- The SDK uses Twisted; run it in a dedicated worker process and bridge sanitised versioned events to Rust. Do not run its reactor inside a Next.js process or the Rust Tokio runtime. The session re-authenticates the app/account and restores recorded market subscriptions when the SDK reconnects.
- Durable token storage, refreshing and injecting the rotated token via `update_access_token`, worker restart supervision and authenticated event transport into Rust remain host-runtime responsibilities and must be completed before a long-running deployment.
- This adapter currently exposes the transport and normalisation building blocks; it is not yet registered as a Rust `CandleProvider` or exposed through the public market-data HTTP API.
- Do not label data live until a demo session has been connected and the source, timestamp and freshness are verified end-to-end.

## References

- [Spotware Python SDK](https://help.ctrader.com/open-api/python-SDK/python-sdk-index/)
- [cTrader OAuth and account authentication](https://help.ctrader.com/open-api/account-authentication/)
- [Historical and live symbol data](https://help.ctrader.com/open-api/symbol-data/)
- [EdgeNest cTrader integration journey](../../docs/CTRADER_INTEGRATION_JOURNEY.md)
- [Advanced terminal implementation plan](../../docs/EDGENEST_ADVANCED_TERMINAL_IMPLEMENTATION_PLAN.md)
