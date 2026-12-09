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


## Managed worker runtime (Phase 1 integration)

The worker is a separate container/process. It never runs inside Next.js or the Rust Tokio runtime.

### Required runtime secrets and settings

- `CTRADER_ENV=demo`
- `CTRADER_CLIENT_ID`, `CTRADER_CLIENT_SECRET`, `CTRADER_REDIRECT_URI`
- `CTRADER_ACCOUNT_ID` (the authorised demo account only)
- `CTRADER_TOKEN_KEY`: URL-safe base64 encoding of exactly 32 random bytes (AES-256-GCM key; inject from a secret manager)
- `CTRADER_TOKEN_FILE`: encrypted token file path; defaults to `/var/lib/edgenest/ctrader/tokens.enc`
- `CTRADER_RUST_INGEST_URL`: HTTPS URL of the market-data service
- `CTRADER_INGEST_TOKEN`: high-entropy service-to-service bearer secret; inject independently into worker and Rust API

Generate a key outside the repository, for example with Python's `secrets.token_bytes(32)` and URL-safe base64 encoding. Never commit it or print it in build logs.

### Bootstrap and run

1. Build the container from this directory.
2. Mount a persistent, private volume at `/var/lib/edgenest/ctrader`.
3. Inject the secrets above through the deployment platform's secret manager.
4. Run `edgenest-ctrader-token-bootstrap` once in an operator-controlled session. It prints the OAuth URL, validates the returned state, accepts the authorisation code through hidden input, exchanges it and writes only AES-256-GCM encrypted tokens.
5. Start `edgenest-ctrader-worker`.

The worker refreshes tokens before expiry, persists each rotated token atomically with mode 0600, handles token invalidation, and sends only versioned event envelopes to Rust over HTTPS. The bounded queue applies backpressure; delivery failure stops the transport and causes the supervisor to restart rather than silently accepting a dropped feed.

The initial auto-subscription set is intentionally limited to EURUSD, GBPUSD and XAUUSD: account snapshot, symbol metadata, historical M1 candles for the recent seven-day window, live quotes and M1 updates. Extend the watchlist only after verifying broker symbol names and request budgets.

### Rust market-data service

Set `CTRADER_INGEST_TOKEN` on the market-data API. The worker posts to:

- `POST /internal/v1/market-data/ctrader/events` — bearer-authenticated, demo-only event ingestion.
- `GET /api/v1/market-data/ctrader/health` — public feed state, age and stale threshold (does not disclose account ID).
- `GET /api/v1/market-data/ctrader/quote?account_id=...&instrument=...` — bearer-authenticated account-scoped latest quote.

The cTrader candle provider is registered as `ctrader` and is selectable only when the provider registry reports it available after receiving a fresh authenticated event. Historical chart candles are served through the existing provider-neutral `GET /api/v1/market-data/candles?provider=ctrader` route.

**Deployment boundary:** configure the Rust service's ingest token and the worker's matching token using encrypted platform secrets. The account-scoped quote route is protected by that service token and must not be exposed through a browser-side shared-secret call. User-authenticated quote streaming is a separate API authorization task before any per-customer quote can be exposed to the frontend.
