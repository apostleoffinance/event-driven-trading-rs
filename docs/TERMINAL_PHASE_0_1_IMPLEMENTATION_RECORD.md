# Terminal Phase 0–1 Implementation Record

**Branch:** `feat/terminal-phase-0-1-market-data-ctrader`  
**Scope:** architecture contracts and cTrader demo/read-only connector foundation  
**Status:** implementation slice in review; authenticated provider integration remains gated on operator credentials and runtime validation.

## Phase 0 — architecture and contracts

### Decisions

1. EdgeNest owns canonical instruments, chart/workspace state and research objects; providers only supply market data.
2. Existing `crates/market-data` and `MarketAnalysisChart` remain the chart data path. No parallel chart renderer or frontend provider socket is introduced.
3. Historical candle prices already use chart-oriented `f64`; the new quote/event boundary preserves financial values as decimal strings.
4. Provider identity, environment, classification, timestamps and freshness are first-class metadata.
5. cTrader is an isolated Python/Twisted transport adapter. Rust remains the canonical domain and persistence authority.
6. cTrader account access uses OAuth `accounts` scope (view-only), not `trading`.
7. No order-related protobuf messages or order methods are part of the adapter.

### Code delivered

- `frontend/src/features/terminal/types.ts`: schema-versioned TypeScript contracts for workspaces, modules, grid positions, chart layouts, indicator configs, drawings and local recovery drafts.
- `frontend/src/features/terminal/module-catalog.ts`: typed read-only module catalogue and starter sizing metadata.
- `crates/market-data/src/stream.rs`: versioned read-only quote and provider-capability contracts, decimal-string validation and unit tests.
- `crates/market-data/src/lib.rs`: exports the new stream contract module.
- Existing candle endpoint/provider traits are unchanged, preserving backward compatibility.

### Phase 0 remaining

- Durable terminal workspace API/schema and chart research persistence remain tracked in issue #277 and are not silently included in this market-data PR.
- A streaming quote HTTP/WebSocket endpoint is not yet exposed by the Rust service; this PR establishes the shared contract first.

## Phase 1 — cTrader demo data foundation

### Official protocol facts applied

- Spotware's official Python SDK uses Twisted asynchronous TCP.
- OAuth account scope grants view-only account information/statistics; trading scope grants trading operations and is not requested.
- The authorisation code is short-lived and must be exchanged for tokens.
- Historical trendbars use relative OHLC values scaled by 100,000; live spot values use the same price scale.
- Spot subscription is required before live trendbar subscription.
- Spotware documents 50 requests/second for non-historical requests and 5 requests/second for historical requests. The connector applies lower local token-bucket ceilings (40 and 4 respectively).

### Code delivered

- `oauth.py`: read-only OAuth URL, state helper, token exchange, refresh and in-memory rotation coordinator.
- `sdk_session.py`: demo endpoint only; application auth; account-list and live/demo environment verification; selected-account auth; normalised account/symbol/quote/candle events; read-only history and subscription requests; subscription restoration after transport reconnect.
- `market_data.py` and `account.py`: Decimal-based trendbar, quote and balance normalisation; invalid prices, timestamps, crossed quotes, missing money precision and live/unverified account identity rejected.
- `events.py`: schema-versioned, account-scoped, demo-only read-only event envelope.
- `rate_limit.py`: conservative per-connection normal and historical request buckets.
- Tests: OAuth URL/state, token parsing and refresh, decimal conversion, quote omissions, event schema and rate limiting.

### Operational requirements not embedded in source

- Spotware app approval, client ID/secret, redirect URI and a user-authorised demo account must be supplied by the operator.
- The host must store OAuth tokens in an encrypted secret store; this package does not persist secrets to disk.
- Run the Twisted SDK in a dedicated worker process, not in Next.js or inside the Rust Tokio runtime.
- The session re-authenticates the app/account and restores active subscriptions when the Twisted client reconnects. A host supervisor still owns worker process restarts, durable refresh-token storage/rotation and health reporting.
- The Python connector emits versioned normalised events to its host callback, handles live trendbars carried within spot events, restores subscriptions after reconnect and surfaces account/token invalidation for host-driven token rotation. It is not yet registered as a Rust `CandleProvider` and does not publish to the Rust service over an authenticated ingestion transport. Do not present cTrader data in the terminal as connected until this final vertical slice is implemented and verified.

## Validation checklist

- [ ] Python tests and static checks pass in the adapter environment.
- [ ] Rust market-data crate tests pass.
- [ ] Rust workspace checks pass without changing existing QOS gates.
- [ ] CI checks pass for the implementation PR.
- [ ] SDK dependency audit completed against the pinned dependency lock.
- [ ] Operator supplies approved app credentials and demo account; authenticated handshake verified.
- [ ] End-to-end demo account, symbol, candle and live quote event reaches Rust with freshness/provenance metadata.
- [ ] Disconnect, stale feed, rate-limit, refresh and restart recovery verified.

A test is only marked complete when its result is observed. Credentials and external account availability are explicit prerequisites, not simulated acceptance.


## Phase 1 integration slice — managed worker and Rust ingestion

Implemented on `feat/ctrader-managed-worker-rust-ingestion`:

- AES-256-GCM encrypted token store with atomic replacement and private file permissions.
- Operator-run OAuth bootstrap command; OAuth state is checked before code exchange.
- Managed worker entry point and container image, isolated from Next.js and Tokio.
- Bounded asynchronous HTTPS event transport with bearer authentication, retry and fail-closed backpressure.
- Rust cTrader event ingestion endpoint, demo/read-only/schema validation, in-memory candle/quote read model, candle provider registration and feed health/freshness.
- Existing provider-neutral candle API can serve cTrader M1 history once events arrive.
- Chart UI can display cTrader demo connection/freshness status using the feed-health endpoint.

Operational constraints:
- Worker starts only after encrypted OAuth token bootstrap.
- The initial auto-subscription list is EURUSD, GBPUSD and XAUUSD; M1 history/live bars and quote subscriptions only.
- Account-scoped quote API is service-token protected. It is not safe to call from the browser; customer-authenticated quote delivery remains a separate authorization task.
- The current Rust read model is in-memory. It is appropriate for the first demo vertical slice but not durable production market-data storage.
- No real cTrader credentials or demo account were available to this implementation session; no authenticated handshake or live feed smoke test is claimed.
