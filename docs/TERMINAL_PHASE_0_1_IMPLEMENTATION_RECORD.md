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
- `sdk_session.py`: demo endpoint only; application auth; account-list verification; selected-account auth; read-only account, symbols, historical trendbars and quote/live-bar subscription request helpers.
- `market_data.py`: Decimal-based trendbar and quote normalisation; invalid prices, timestamps and crossed quotes rejected.
- `events.py`: schema-versioned, account-scoped, demo-only read-only event envelope.
- `rate_limit.py`: conservative per-connection normal and historical request buckets.
- Tests: OAuth URL/state, token parsing and refresh, decimal conversion, quote omissions, event schema and rate limiting.

### Operational requirements not embedded in source

- Spotware app approval, client ID/secret, redirect URI and a user-authorised demo account must be supplied by the operator.
- The host must store OAuth tokens in an encrypted secret store; this package does not persist secrets to disk.
- Run the Twisted SDK in a dedicated worker process, not in Next.js or inside the Rust Tokio runtime.
- A host supervisor must own worker restart/reconnect, refresh-token persistence and health reporting before long-running deployment.
- The Python connector is not yet registered as a Rust `CandleProvider`, nor does it publish to the Rust service over an authenticated ingestion transport. Do not present cTrader data in the terminal as connected until this final vertical slice is implemented and verified.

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
