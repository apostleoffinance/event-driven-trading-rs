# EdgeNest cTrader Integration Guide

**Purpose:** Strategic and technical guide for integrating cTrader Open API into EdgeNest.  
**Repository:** https://github.com/apostleoffinance/event-driven-trading-rs  
**Research context:** December 2026  
**Initial integration posture:** Read-only account connectivity. Trading-enabled functionality is a later, separately gated phase.

---

## 1. Executive summary

cTrader can become a major connectivity and distribution channel for EdgeNest—not merely another broker integration. The opportunity is to build a multi-venue trading operating and intelligence platform:

- Traders connect existing cTrader accounts to EdgeNest.
- EdgeNest provides portfolio monitoring, risk management, journaling, performance analytics and market intelligence.
- Strategy developers publish strategies that can eventually be deployed across compatible accounts and venues.
- Brokers and prop firms may use EdgeNest as an analytics, risk or client-retention layer through separate agreements.

**Strategic positioning:** EdgeNest should become the operating and intelligence layer for active traders, strategy developers and trading businesses. cTrader should be one of the platforms EdgeNest connects to, not the platform that defines EdgeNest.

Recommended sequence: read-only connectivity → journal and analytics → risk intelligence → market intelligence → cTrader plugin → strategy platform → controlled execution/copy trading → developer and broker platform.

An active Open API application does not automatically grant individual account authorisation, broker-wide access, commercial distribution rights or permission to provide regulated investment/account-management services.

## 2. Strategic opportunity and cTrader integration surfaces

### 2.1 Open API

Open API is the primary integration route. It enables authorised third-party applications to access account information, market data, historical data, orders, deals and positions. Trading operations require the appropriate permission.

| Capability | EdgeNest application |
|---|---|
| OAuth account access | Secure onboarding and account connection |
| Account/trader information | Account registry and dashboard |
| Live bid/ask subscriptions | Market monitor and alerts |
| Historical trendbars/ticks | Charts, research and execution analysis |
| Symbol specifications | Instrument-aware risk and sizing |
| Positions and pending orders | Portfolio monitoring |
| Deals and order history | Journal and performance analytics |
| Cash-flow history | Deposits, withdrawals and capital-flow reporting |
| Reconciliation snapshots | Recovery and venue-state comparison |
| Trading operations | Order management when trading scope is authorised |

### 2.2 cTrader plugins

cTrader supports web-based plugins built using its plugin SDK. A potential **EdgeNest Trader Intelligence Plugin** could surface account health and risk score, daily drawdown, portfolio exposure, trading session and market conditions, upcoming high-impact economic events, historical instrument performance, strategy rules and sizing, trade review, journaling and AI-assisted post-trade analysis.

The plugin can distribute EdgeNest inside the cTrader workflow. It is not simply an arbitrary embedded website: verify supported plugin APIs, authentication, account-context access, platform compatibility and review requirements before implementation.

### 2.3 cTrader Store

The Store includes cBots, indicators, plugins and copy strategies. It may provide a discovery channel for an EdgeNest plugin. Before launch, verify current seller verification, product review, commission/revenue-share, external SaaS billing and data-handling rules. Do not assume Store rules for paid algorithms apply identically to every plugin or SaaS-linked product.

## 3. API permissions, limits and data rights

### Read-only stage

Request `scope=accounts` for the first integration. This supports account information, positions, orders, trade history, journal ingestion, analytics, risk calculations, market data where available, alerts and recommendations.

### Trading-enabled stage

`scope=trading` adds permitted trading operations. Potential features include order submission, modification, cancellation, closing/reducing positions, automated strategies and copy execution.

Do not request trading permission just to simplify development. Enable it only after read-only reliability and execution conformance are established.

Published Open API limits have included 50 non-historical requests per second and five historical requests per second per connection. Verify current limits. Prefer subscriptions, caching, batching, throttling and controlled historical backfills over continuous polling.

Market-data access does not automatically grant redistribution rights. Review Spotware terms, broker-specific conditions, display and redistribution rights, retention, privacy, user consent and derived-data rights before commercial launch.

## 4. Competitive and ecosystem landscape

The following products illustrate different categories around cTrader. Descriptions are primarily based on company-published information and Spotware ecosystem material, not independent audits of market share or performance.

| Product/company | Category | Lesson for EdgeNest |
|---|---|---|
| Quantower | Multi-asset trading terminal | Extend existing broker accounts into multi-venue workspaces |
| Duplikium | Cloud trade copier | Cross-platform copying is established; differentiate through risk |
| Brokerpilot | Broker risk and flow analytics | Risk intelligence can be a standalone B2B product |
| Acuity Trading | News and research | Link information to actual account exposure |
| TradingView | Charting and trading interface | Complement charting rather than recreate it |
| FPFX Tech / Axcera | Prop/broker technology | Prop firms need wider operational infrastructure |
| FXStreet | News and economic calendar | Potential external intelligence category |
| SkaleCRM / FXBackOffice | Broker CRM/back office | Broker operations are a distinct customer segment |
| cTrader Copy | Native copy trading | Do not simply duplicate native copying |
| cTrader AI Agent Connect | AI/agent integration | Basic account chatbot is not a defensible differentiator |

### Competitive lessons

- **Quantower:** broker-agnostic tools can add value without replacing cTrader.
- **Duplikium:** basic copying is not enough; EdgeNest needs follower-specific risk, cross-venue routing and execution analytics.
- **Brokerpilot:** broker-wide visibility may require a different access model from an individual user's Open API authorisation.
- **Acuity:** market information becomes more useful when connected to portfolio exposure.
- **TradingView:** users value their preferred terminal; EdgeNest should complement existing interfaces.
- **cTrader Copy:** Open API should not be assumed to expose Copy's internal marketplace, investor allocation, settlement or provider administration.
- **cTrader AI Agent Connect:** differentiate through persistent cross-platform context, governance and risk controls.

## 5. cTrader Copy and EdgeNest's strategy opportunity

cTrader Copy allows providers to make live trading accounts available for copying and investors to allocate funds to copy accounts. Its model includes performance, management and volume fees. Published maximum fee figures have included 40% performance, 10% annual management and $10 per million copied volume; verify current terms before relying on these numbers.

Operational considerations include provider eligibility, live/demo restrictions, hedging-account requirements, instrument availability, margin, volume constraints and follower execution differences.

### EdgeNest's differentiated copy architecture

```text
EdgeNest Strategy Runtime
        |
Canonical Strategy Event Publisher
        |
Copy Engine
        |
Follower Eligibility and Compatibility
        |
Follower-specific Risk and Sizing
        |
Rust OMS
        |
Venue Adapter
        |
Execution and Reconciliation
```

Use exposure events rather than blindly mirroring raw orders:

- `OpenExposure`
- `IncreaseExposure`
- `ReduceExposure`
- `CloseExposure`

Each follower has independent risk budgets, sizing, venue/instrument compatibility, margin checks, volume-step constraints, slippage limits, execution state, kill switch and reconciliation.

Example: a strategy opens EURUSD long. One follower has $5,000 equity and a 0.5% risk cap; another has $20,000 equity and a 0.25% cap. An account without the instrument rejects the event. An account with insufficient margin rejects or defers it according to policy.

Follower fills and returns will differ. EdgeNest must report actual execution and rejection outcomes.

## 6. Recommended EdgeNest architecture

### 6.1 Core principle

cTrader should be a connectivity provider feeding shared EdgeNest services—not a separate product backend.

```text
Product Interfaces
  Dashboard | Journal | Risk | Strategies | Developer API | Copy
                         |
Shared Platform Services
  Identity/Tenancy | Account Registry | Portfolio | Risk | OMS
  Strategy Runtime | Audit | Billing
                         |
Connectivity and Event Layer
  cTrader Adapter | MT5 Gateway | Crypto Adapters | Future Venues
                         |
PostgreSQL + Event History + Reconciliation
```

### 6.2 Existing EdgeNest foundations

The repository has been structured as a Rust modular monolith with:

- `domain`: shared trading primitives.
- `events`: typed asynchronous events.
- `strategy-runtime`: strategy intent processing.
- `risk-engine`: deterministic pre-trade risk.
- `account-engine`: account registry and state.
- `execution-engine`: OMS lifecycle and idempotency.
- `venue-connectors`: broker/venue adapters.
- `persistence`: PostgreSQL and SQLx.
- `trading-runtime`: continuous trading loop.
- `reconciliation`: internal-versus-venue comparison.
- `intent-bridge`: Python-to-Rust strategy bridge.

Existing principles include risk-before-execution, stable idempotency, exact decimals, fail-closed freshness, explicit unknown outcomes and no credential leakage.

The current `VenueAdapter` is deliberately read-only. Simulation execution is separately sealed. cTrader work must respect these boundaries.

### 6.3 Proposed connector structure

Proposed target layout—not a claim that all directories already exist:

```text
adapters/
  ctrader/
    connector/
      auth/
      connection/
      protocol/
      subscriptions/
      account/
      market_data/
      normalisation/
      recovery/
    contracts/
    tests/
```

Responsibilities: OAuth and token lifecycle; persistent connection management; account and market-data subscriptions; normalisation into EdgeNest domain events; reconnection, health monitoring and reconciliation.

### 6.4 Python versus Rust

Start with Python and Spotware's official Python SDK as an isolated protocol adapter. Keep Rust authoritative for domain logic, risk, OMS, persistence and execution state.

The Python adapter must not bypass Rust to submit orders. Keep event contracts language-neutral so the adapter can later be replaced with Rust if justified.

The Python SDK uses Twisted and supports TCP rather than the WebSocket standard; the underlying Open API supports TCP and WebSocket. Review SDK maintenance, dependency security and runtime compatibility before production use.

| Component | Technology | Responsibility |
|---|---|---|
| cTrader protocol adapter | Python | OAuth, TCP, Protobuf, messages |
| Event contracts | JSON/Protobuf schema | Stable internal contracts |
| Event processing | Rust/Tokio | Domain events and state |
| Risk engine | Rust | Risk decisions |
| OMS | Rust | Order lifecycle and idempotency |
| Persistence | PostgreSQL | Durable account/order/audit state |
| API | Rust services | Tenant-scoped account and trading API |
| Frontend | Next.js | Dashboard, analytics and journal |
| cTrader plugin | TypeScript/JavaScript | Embedded trader interface |

## 7. OAuth, account lifecycle and security

```text
User starts connection
  -> EdgeNest creates OAuth request
  -> User authorises through cTrader ID
  -> Dedicated backend callback receives code
  -> Backend exchanges code for tokens
  -> Account discovery and authentication
  -> Read-only subscriptions and ingestion
```

Use a dedicated backend callback, not the homepage. Example only: `https://api.edgenest.com/integrations/ctrader/callback`. The final URI must match the registered application and actual API domain.

OAuth documentation has described a short-lived authorisation code, default access-token lifetime of 30.4 days and refresh token without a stated expiry. Verify current documentation and actual token response values.

Security requirements:

- Encrypt refresh tokens at rest.
- Store client secret in backend secret storage.
- Never expose credentials to browser code.
- Support refresh, revocation and user disconnection.
- Separate demo and live environments.
- Record consent and granted scope.
- Redact credentials from logs.
- Enforce tenant isolation.
- Never put secrets in chat or source control.

Maintain the required heartbeat (documentation has specified 10 seconds), supervised connections, bounded queues, backpressure, stale-data detection, controlled reconnect/backoff, token refresh and health metrics.

## 8. Canonical event contracts

cTrader protocol messages must be normalised into stable provider-neutral EdgeNest contracts.

Illustrative EdgeNest event—not a verified cTrader wire payload:

```json
{
  "schema_version": "1.0",
  "event_id": "evt_01...",
  "provider": "ctrader",
  "tenant_id": "tenant_123",
  "account_id": "account_456",
  "event_type": "position.updated",
  "occurred_at": "2026-12-08T12:30:00Z",
  "instrument": {
    "provider_symbol_id": "1",
    "symbol": "EURUSD"
  },
  "position": {
    "provider_position_id": "123456",
    "side": "BUY",
    "volume": "10000",
    "entry_price": "1.08500",
    "stop_loss": "1.08000",
    "take_profit": "1.09500"
  },
  "source_sequence": "sequence_789"
}
```

Verify actual units, identifiers, timestamps, precision and message semantics in the adapter.

| Family | Example events |
|---|---|
| Connection | Connected, Disconnected, Reauthorised |
| Account | AccountDiscovered, AccountSnapshotUpdated |
| Instrument | SymbolDiscovered, SpecificationUpdated |
| Market data | QuoteUpdated, BarUpdated, DepthUpdated |
| Order | OrderCreated, OrderUpdated, OrderRejected |
| Execution | DealCreated, PositionOpened, PositionModified, PositionClosed |
| Cash flow | DepositRecorded, WithdrawalRecorded |
| Recovery | SnapshotReceived, ReconciliationMismatch |

Durable events need schema version, unique ID, tenant/account identity, provider identifiers, type, source/ingestion timestamps, correlation metadata, deduplication strategy, explicit units/precision and source sequence where available. Avoid binary floating point for financial values; use exact decimal representations.

## 9. Reconciliation and recovery

A real-time stream alone is insufficient. Combine:

1. Initial account snapshot.
2. Live event processing.
3. Durable event persistence.
4. Periodic/recovery snapshots.
5. Reconnect recovery.
6. Duplicate-event protection.
7. Missing-event detection.
8. Explicit mismatch handling.

Use cTrader reconciliation functionality for current open positions and pending orders. Broker records remain authoritative for accepted orders, deals, positions and balances.

Never silently overwrite discrepancies. Record explicit outcomes such as matched, missing internally, missing at venue, quantity mismatch, price mismatch, status mismatch or unknown/investigation required.

## 10. Market intelligence architecture

- **Layer 1 — venue data:** cTrader prices, bars, historical data, positions, symbol specifications, orders, deals and execution information.
- **Layer 2 — external intelligence:** economic calendar, news, macro data, sentiment, crypto/onchain metrics and research feeds.
- **Layer 3 — EdgeNest intelligence:** exposure, portfolio correlation, event risk, trading behaviour, strategy analytics and AI explanations.

Example: identify multiple positions with USD exposure, calculate aggregate risk and alert the trader about an upcoming US economic release. cTrader is not the sole source for all market information.

## 11. AI and agent strategy

A basic AI chatbot that reads an account or submits trades is not enough. EdgeNest should build a **Risk and Strategy Intelligence Agent** with persistent cross-platform context and governed actions.

Potential questions:

- How much risk budget have I consumed today?
- Which positions are exposed to the next US CPI release?
- How correlated are my open positions?
- Which strategy has the largest recent drawdown?
- Am I trading outside my defined session?
- What patterns explain my losing trades?
- Which accounts can accept a new trade within current risk limits?

An agent must never bypass the shared Rust risk engine and OMS. Exposure-changing actions require explicit authorisation and account-specific risk evaluation.

## 12. Product opportunities ranked

| Priority | Product | Scope | Strategic reason |
|---:|---|---|---|
| 1 | EdgeNest Connect | Account connection, snapshots, positions, orders, deals | Data foundation |
| 2 | Journal and Analytics | Automatic import, P&L, MAE/MFE, sessions and performance | Daily recurring use |
| 3 | Risk Intelligence | Drawdown, exposure, sizing, margin and correlation | Clear paid value |
| 4 | Market Intelligence | Calendar, news and event exposure | Contextual insight |
| 5 | Strategy Platform | Registry, validation, forward tracking and versioning | Developer ecosystem |
| 6 | Copy and Risk Router | Multi-master/follower, cross-venue risk-aware execution | High potential, high complexity |
| 7 | Developer Platform | APIs, SDKs, webhooks, event streams and billing | Third-party ecosystem |
| 8 | Broker/Prop Suite | Risk monitoring, client analytics and branded plugins | B2B expansion |

## 13. Implementation roadmap

### Stage 0 — provider validation

- Confirm application status and Sandbox access.
- Verify Client ID and credentials securely.
- Confirm redirect URI and `accounts` scope.
- Verify demo account authorisation.
- Review SDK compatibility, dependencies and terms.
- Check broker/prop-firm policies.

**Exit:** demo account authenticates in read-only scope.

### Stage 1 — read-only connectivity

- OAuth lifecycle.
- Demo connection.
- Account discovery and snapshots.
- Symbol specifications.
- Quote subscriptions.
- Open positions and pending orders.
- Historical deals and orders.
- Reconnect/recovery and health metrics.

**Exit:** reliable, monitored and reconciled demo connection.

### Stage 2 — Trader Intelligence MVP

- Automatic journal ingestion.
- Net/gross P&L.
- MAE/MFE.
- Session and instrument analytics.
- Portfolio exposure and drawdown.
- Risk alerts.
- Calendar and news integration.

**Exit:** users receive value without changing their trading workflow.

### Stage 3 — cTrader plugin

- Build EdgeNest Trader Intelligence Plugin.
- Embed selected analytics.
- Secure EdgeNest authentication.
- Test desktop, web and mobile.
- Submit for Store review if appropriate.
- Validate subscription and SaaS linking rules.

**Exit:** EdgeNest is usable/discoverable inside cTrader.

### Stage 4 — controlled trading and strategies

- Obtain trading permission.
- Complete Rust risk/OMS and adapter conformance.
- Implement demo order lifecycle.
- Add strategy runtime and versioning.
- Test follower-specific sizing.
- Implement event-driven copy execution and execution analytics.

**Exit:** controlled demo execution, reconciliation and recovery accepted before live rollout.

### Stage 5 — platform and commercial expansion

- Public developer API, keys and SDKs.
- Strategy marketplace.
- Broker/prop partnerships.
- White-label plugins.
- Billing/revenue share.
- Cross-platform account aggregation.

**Exit:** commercially validated multi-platform infrastructure.

## 14. Stage 1 acceptance criteria

| Area | Required evidence |
|---|---|
| OAuth | User grants and revokes access |
| Account identity | Correct account and environment |
| Account state | Balance, equity and margin correctly normalised |
| Instruments | Symbol mapping and specifications verified |
| Market data | Bid/ask timestamps and freshness validated |
| Positions | Open positions match cTrader |
| Orders | Pending orders match cTrader |
| History | Deals and historical records match |
| Reconnection | Recovers without corrupting state |
| Token lifecycle | Expired access token refreshes |
| Reconciliation | Differences surfaced, not overwritten |
| Security | Secrets/tokens protected and redacted |
| Operations | Health, readiness, metrics and alerts |

## 15. Commercial models

### Trader subscription

- Free: one account, basic portfolio and account health.
- Pro: multiple accounts, journal, analytics and risk monitoring.
- Premium: advanced portfolio risk, market intelligence and AI.
- Professional: strategy analytics, advanced reporting and higher limits.

Validate willingness to pay and infrastructure cost before setting prices.

### Strategy marketplace

Potential monthly subscriptions, performance-linked fees where permitted, developer revenue share and research subscriptions. Distinguish backtests from verified forward results; disclose fees, slippage, drawdown and execution differences.

### Broker and prop-firm partnerships

Potential branded plugins, trader risk dashboards, client analytics, prop evaluation monitoring, alerts, engagement tools and white-label analytics. Requires separate technical access, agreements and responsibilities; individual Open API access is not broker-wide access.

### Developer API

Potential billing by connected account, API request, event-stream usage, strategy deployment, execution usage and premium analytics.

## 16. Build versus integrate

| Capability | Recommendation |
|---|---|
| Account connection | Build |
| Trade-history ingestion | Build |
| Portfolio analytics | Build |
| Risk engine | Build |
| Economic calendar | Integrate |
| Financial news | Integrate |
| Charting | Integrate/reuse |
| AI analysis | Build orchestration; integrate models |
| Strategy research | Build |
| Copy execution | Build later behind risk/OMS |
| Broker CRM | Partner |
| Liquidity/bridge infrastructure | Partner |
| cTrader plugin | Build |

## 17. Commercial, technical and regulatory boundaries

- Active Open API application is not a broker partnership.
- Individual account authorisation does not grant broker-wide client or dealing-desk data.
- Open API should not be assumed to expose cTrader Copy's internal marketplace or settlement.
- API access to market data does not automatically permit redistribution.
- Trading permission does not authorise EdgeNest to provide every possible managed or investment service.
- Automated trading requires per-account risk limits, explicit consent, durable idempotency, reconciliation, failure handling, kill switches, audit and legal review.
- Managed strategies, copy trading and discretionary account management require jurisdiction- and service-specific legal analysis.

## 18. Repository status and implementation boundaries

Repository: https://github.com/apostleoffinance/event-driven-trading-rs

Previously reviewed work (recheck current status before relying on it):

- [PR #218 — cTrader integration journey](https://github.com/apostleoffinance/event-driven-trading-rs/pull/218): documentation and architecture decision record.
- [PR #220 — Python read-only connector scaffold](https://github.com/apostleoffinance/event-driven-trading-rs/pull/220): package scaffold and fail-closed demo configuration; it did not implement OAuth, live connection or ingestion at the time reviewed.
- [Issue #219 — Phase 0–1 provider validation and connector](https://github.com/apostleoffinance/event-driven-trading-rs/issues/219).

Guardrails:

- Keep `VenueAdapter` read-only until a separately reviewed execution contract is approved.
- Keep simulation execution separate and sealed.
- Do not bypass Rust risk engine or OMS.
- Do not add broker order submission through Python.
- Do not change MT5/QOS release gates as part of cTrader work.
- Do not declare production readiness from a successful login alone.
- Keep cTrader as a parallel connector initiative until its acceptance gates pass.

## 19. Operational checklist

### Provider and credentials

- [ ] Application active status confirmed.
- [ ] Sandbox/Playground access confirmed.
- [ ] Client ID and secret stored securely.
- [ ] Redirect URI registered and tested.
- [ ] `accounts` scope verified.
- [ ] Demo account available and authorised.
- [ ] SDK/dependencies reviewed.
- [ ] Broker/prop-firm policies checked.

### Connector

- [ ] OAuth authorisation and token exchange work.
- [ ] Token refresh works.
- [ ] Account discovery/authentication work.
- [ ] Heartbeat and connection supervision work.
- [ ] Throttling and backpressure work.
- [ ] Quotes and symbol specs normalised.
- [ ] Positions, orders and history ingested.
- [ ] Reconnect and recovery tested.
- [ ] Reconciliation implemented.
- [ ] Health, metrics and structured logs available.

### Platform and product

- [ ] Canonical event schema versioned.
- [ ] Tenant/account isolation tested.
- [ ] Exact decimal handling verified.
- [ ] Duplicate-event handling tested.
- [ ] Stale-data behaviour fails closed.
- [ ] PostgreSQL persistence and audit verified.
- [ ] No Python-to-venue execution bypass.
- [ ] Journal calculations match cTrader records.
- [ ] Risk calculations tested.
- [ ] Data rights reviewed.
- [ ] Consent and disconnect flows implemented.
- [ ] Security review and demo acceptance completed.
- [ ] Support and incident runbooks prepared.
- [ ] Production approval granted separately.

## 20. Principal risks and mitigations

| Risk | Mitigation |
|---|---|
| SDK maintenance/compatibility | Pin and test dependency; keep adapter replaceable |
| API rate limits | Subscriptions, batching, throttling and backpressure |
| Connection interruption | Reconnect, snapshots and reconciliation |
| Duplicate/out-of-order events | Idempotency, sequence handling and audit |
| Symbol/volume differences | Specification normalisation and conformance tests |
| OAuth compromise | Encryption, least privilege, revocation and redaction |
| Data licensing | Verify redistribution rights before resale |
| Broker policy differences | Validate each broker/account programme |
| Premature live execution | Read-only first; enforce Rust risk/OMS gates |
| Follower execution differences | Follower-specific risk and transparent reporting |
| Premature marketplace complexity | Validate Connect, Journal and Risk first |

## 21. Final strategic recommendation

The strongest opportunity is not another cTrader terminal, basic copier or AI chatbot. It is the operating and intelligence layer connecting accounts, strategies, risk and market context across platforms.

Recommended order:

1. EdgeNest Connect.
2. EdgeNest Journal.
3. EdgeNest Risk Intelligence.
4. EdgeNest Market Intelligence.
5. EdgeNest cTrader Plugin.
6. EdgeNest Strategy Platform.
7. EdgeNest Copy and Risk Router.
8. EdgeNest Developer and Broker Platform.

**Guiding principle:** build the data, risk and intelligence foundation first. Automated execution and copy trading must sit on top of that foundation and must never bypass it.

## 22. Research references

Use current official documentation as the source of truth before implementation. API schemas, Store policies, fees, rate limits and product capabilities can change.

### cTrader / Spotware

- [cTrader Open API documentation](https://help.ctrader.com/open-api/)
- [Open API authentication](https://help.ctrader.com/open-api/account-authentication/)
- [Open API connection](https://help.ctrader.com/open-api/connection/)
- [Open API message reference](https://help.ctrader.com/open-api/messages/)
- [cTrader Copy](https://help.ctrader.com/ctrader-copy/)
- [cTrader plugins documentation](https://help.ctrader.com/ctrader-plugins/)
- [cTrader Store](https://ctrader.com/)
- [Spotware integrations](https://www.spotware.com/integrations/)
- [cTrader AI Agent Connect](https://www.spotware.com/)

### Ecosystem

- [Quantower](https://www.quantower.com/)
- [Duplikium](https://www.duplikium.com/)
- [Brokerpilot](https://brokerpilot.com/)
- [Acuity Trading](https://acuitytrading.com/)
- [TradingView](https://www.tradingview.com/)
- [FPFX Tech](https://fpfxtech.com/)
- [FXStreet](https://www.fxstreet.com/)

### EdgeNest

- [EdgeNest repository](https://github.com/apostleoffinance/event-driven-trading-rs)
- [PR #218](https://github.com/apostleoffinance/event-driven-trading-rs/pull/218)
- [PR #220](https://github.com/apostleoffinance/event-driven-trading-rs/pull/220)
- [Issue #219](https://github.com/apostleoffinance/event-driven-trading-rs/issues/219)

---

*End of guide.*
