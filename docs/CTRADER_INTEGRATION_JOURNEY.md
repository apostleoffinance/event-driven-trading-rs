# EdgeNest cTrader Integration Journey

**Status:** Product/architecture decision record and implementation guide  
**Created:** 2026-12-05  
**Scope:** cTrader Open API integration for EdgeNest's Forex/CFD connectivity, automated execution, strategy deployment and centrally operated copy trading  
**Authority:** `RULES.md`, the Trading Systems Engineering Constitution, existing QOS gates and the venue adapter contract remain authoritative for safety. This document does not authorise live trading or waive an existing release gate.

> **Purpose:** Keep the cTrader integration journey in one place so product, backend, infrastructure, security and operations work toward the same target. Update this document when a decision changes; do not silently diverge from it.

---

## 1. Executive decision

EdgeNest should support cTrader through **cTrader Open API**, using OAuth-based account authorisation and a native Rust adapter behind the existing venue-neutral execution boundary.

Strategic direction:

- Treat cTrader as a **first-class Forex/CFD connectivity adapter** and the preferred API-led path for new cTrader-compatible broker integrations.
- Retain MT5 as a separate adapter for brokers and prop programmes whose customers use MT5. Do not try to make cTrader a universal replacement for MT5.
- Keep crypto exchange integrations (e.g. OKX, Binance, Kraken) as separate venue adapters. cTrader is not a crypto exchange connectivity layer.
- Keep strategy logic, risk decisions, OMS state, copy allocation and customer-facing APIs venue-neutral.
- Do not require customers to run a cTrader desktop terminal or maintain a personal VPS for the Open API integration. EdgeNest still operates continuously available backend services and secure connection infrastructure.

### Important repository sequencing note

The repository's existing platform plan prioritises proving the managed MT5 gateway and its QOS-013/014/015 release gates. This document records the cTrader direction discussed for EdgeNest; it **does not automatically cancel, bypass or mark complete** those existing milestones. Before implementation sequencing is changed, reconcile this document with `ROADMAP.md`, `docs/EDGENEST_PLATFORM.md` and the current QOS task state in a reviewed change. No team should infer that cTrader work is permission to weaken existing safety gates.

## 2. Product context: what EdgeNest is building

EdgeNest is a quantitative trading and execution platform, not simply a signal seller or a terminal wrapper.

The intended capabilities are:

1. **Quant strategy catalogue:** first-party strategies initially, with approved third-party strategy developers later.
2. **Automated strategy execution:** strategies emit standardised trade intents/events; they never hold broker credentials or submit venue orders directly.
3. **Centralised copy trading:** EdgeNest operates master strategy deployments and distributes strategy events to followers. It does not blindly mirror raw master-account orders.
4. **Multi-venue account connectivity:** cTrader, MT5 and selected crypto exchanges behind a common adapter contract.
5. **Trading intelligence:** portfolio, risk, execution quality, trade journal and strategy performance analytics.
6. **Developer and partner infrastructure:** versioned APIs, subscriptions, metering, broker attribution and provider revenue share when commercially and legally approved.

**Positioning:** Quant Strategies. Automated Execution. Trading Intelligence.

## 3. Why cTrader Open API

The main benefit is an API-led account connection model. A customer authorises EdgeNest to access an eligible cTrader account; EdgeNest's backend communicates with cTrader Open API. This avoids making a running desktop terminal the normal per-customer integration dependency.

Expected advantages:

- OAuth account authorisation and revocation.
- API connectivity over supported TCP/WebSocket transports, with Protobuf message contracts and JSON support in the API ecosystem.
- Access to account, symbol, market-data and trading operations supported by the API and the authorised account.
- A cleaner hosted integration model than automating desktop terminals for every cTrader customer.
- A natural fit for a Rust service that owns connection lifecycle, risk, OMS and reconciliation.

What it does **not** remove:

- Always-on compute for EdgeNest's API, strategy runtime, copy engine, risk engine, OMS, connection workers, persistence and monitoring.
- Broker-side execution latency, liquidity constraints, slippage, requotes/rejections or outages.
- The need for durable order state, idempotency, reconnect recovery and reconciliation.
- Broker/prop-firm eligibility, API application approval, user consent, platform rules or legal review.
- The need for MT5 support where customers' accounts are MT5-only.

cTrader's routing or API availability must never be marketed as guaranteed low latency, zero slippage, guaranteed fills or guaranteed returns.

### Official technical references

- cTrader Open API documentation: https://help.ctrader.com/open-api/
- cTrader developer portal: https://developers.ctrader.com/
- cTrader Open API GitHub resources: https://github.com/spotware
- cTrader platform: https://www.ctrader.com/

At implementation time, use the current official documentation and application terms as the source of truth. Reconfirm supported message types, OAuth scopes, API limits, account types, application review requirements and SDK status. Any rate figures discussed during planning (including indicative limits of 50 non-historical requests/second and 5 historical requests/second per connection) are **planning notes only**, not constants to hard-code. Verify current limits and their exact scope before building throttling.

## 4. Target architecture

The cTrader integration is an adapter, not a second trading system.

```text
Customer / EdgeNest UI / External Developer
                  |
          EdgeNest API + Auth
                  |
      Tenant & Account Registry
                  |
       Account Eligibility / Policy
                  |
Strategy -> TradeIntent / StrategyEvent
                  |
        Risk Engine (per account)
                  |
          Order Management (OMS)
                  |
       Venue Adapter Registry
             /          \
      cTrader Adapter   MT5 Adapter     CEX Adapters
             |              |                |
      cTrader Open API   Managed MT5      Exchange APIs
             |              |                |
       Broker account   Broker account   Exchange account
             \              |                /
              \\---- Venue events / snapshots ----/
                              |
                 Persistence + Audit Ledger
                              |
                   Reconciliation Engine
                              |
             Portfolio / Journal / Analytics
```

### Rust component responsibilities

- `domain`: canonical account, instrument, order, fill, position, money and risk types.
- `account-engine`: tenant-scoped account registry, authorisation status and account lifecycle.
- `risk-engine`: pre-trade checks, account/strategy/portfolio limits, sizing and kill switches.
- `execution-engine`: OMS state machine, idempotency, child orders and durable dispatch state.
- `venue-connectors`: venue-neutral adapter contract and provider-specific cTrader implementation.
- `persistence`: durable account, order, fill, position, event and audit records.
- `reconciliation`: compare EdgeNest's state with authoritative broker state.
- `trading-runtime`: orchestration of market data, strategy, risk and execution.
- Future `copy-engine`: master strategy event distribution and follower-specific allocation.

Keep cTrader Protobuf types, OAuth payloads, vendor error codes and transport concerns inside the cTrader adapter/integration module. Do not leak provider-specific structures into the canonical domain model.

### Adapter contract requirements

The cTrader adapter must implement the repository's evolving `VenueAdapter` contract and preserve its invariants:

- Explicit venue and account identity on every account-scoped request.
- Capability discovery; unsupported or unknown capability is not assumed available.
- Typed account snapshots, instrument specifications, orders, fills and positions.
- Stable client-order identity and duplicate-submit protection where the venue semantics permit it.
- Distinct accepted, rejected, pending, partially filled, cancelled and unknown outcomes.
- Async event handling plus snapshot/query recovery.
- Health, freshness, rate-limit and backoff visibility.
- Reconciliation support after reconnect, process restart, stream gap or ambiguous request.
- Exact decimal values for financial state; never use binary floating point as authoritative money/quantity state.

A socket write is not an order acknowledgement. An acknowledgement is not a fill. A cancellation request is not proof of cancellation.

## 5. Customer connection and OAuth lifecycle

Target onboarding:

1. Customer selects **Connect cTrader account** in EdgeNest.
2. EdgeNest starts the official cTrader OAuth authorisation flow using the registered EdgeNest application.
3. Customer signs in with the relevant cTrader identity and consents to the requested access.
4. EdgeNest receives the authorised callback and exchanges the code using the approved server-side flow.
5. EdgeNest identifies the authorised cTrader accounts and asks the customer to select the account(s) to link.
6. EdgeNest stores a tenant-scoped connection record and encrypted token references.
7. EdgeNest performs a read-only initial sync: account identity, account type, currency, balance/equity where available, symbols/instrument metadata, open positions and orders.
8. EdgeNest marks the connection **connected/read-only** only after identity and freshness checks pass.
9. Trading eligibility is a separate state. It requires supported account type, broker/program permission, required scopes, risk configuration and adapter capability checks.
10. Customer can disconnect/revoke access; EdgeNest stops new exposure, handles outstanding orders according to policy, revokes/deletes tokens as appropriate and records the audit event.

### Credential and token security

- OAuth client secret and refresh/access tokens remain server-side; never expose them to frontend code, strategies, logs, events or API responses.
- Encrypt token material using a managed key-encryption design; store only references and metadata in ordinary account rows.
- Restrict token access to the connection service/adapter worker that needs it.
- Apply rotation, expiry, refresh failure, revocation and breach procedures.
- Request only the scopes required for the feature. Never request withdrawal or transfer permissions for a trading integration.
- Separate demo and live authorisations and make environment visible in the UI and API.
- A customer disconnect or provider revocation must block new exposure immediately; do not treat cached account data as permission to continue trading.
- Never ask customers to paste cTrader passwords or API tokens into EdgeNest.

## 6. Account and execution lifecycle

### Connection states

Model connection health independently from trading eligibility. Suggested lifecycle:

`PendingAuthorization -> Authorized -> InitialSync -> ConnectedReadOnly -> TradingEligible`

Failure/terminal states should include `AuthorizationExpired`, `Revoked`, `Degraded`, `Disconnected`, `IdentityMismatch` and `Disabled`. Use explicit state transitions rather than a single boolean `connected`.

### Order flow

1. A strategy or user action emits a canonical `TradeIntent`.
2. EdgeNest validates tenant, strategy deployment, account selection, instrument and request idempotency.
3. Account eligibility checks connection state, account type, broker/program policy, symbol mapping and venue capabilities.
4. Risk engine independently calculates/rejects/resizes the request for each account using fresh equity, exposure, margin and instrument specifications.
5. OMS persists the decision and stable client-order identity before dispatch.
6. cTrader adapter maps the canonical request into supported Open API messages.
7. Adapter records provider acknowledgement and streams order/fill events.
8. Persistence records immutable lifecycle facts; positions/account snapshots are updated from authoritative evidence.
9. Reconciliation compares internal state against cTrader state and resolves gaps.
10. UI and external API report the actual per-account outcome, including partial fill or unknown state.

### Ambiguous execution

If a request may have reached cTrader but EdgeNest does not receive an authoritative response, mark it `Unknown`. Query/reconcile by supported identifiers and account state. Do not blindly resubmit. If provider idempotency semantics are weaker than EdgeNest's internal idempotency, maintain an explicit dispatch ledger and a conservative recovery procedure.

## 7. Centralised copy-trading design

EdgeNest's selected model is **central master strategy execution with event-based follower execution**.

```text
Master Strategy Runtime
          |
    Strategy Event
          |
   Event Publisher
          |
     Copy Engine
          |
   Follower Eligibility
          |
 Follower-specific allocation + risk
          |
       Follower OMS
          |
    Venue Adapter(s)
          |
   Independent fills / positions
          |
      Reconciliation
```

Do not copy raw master broker orders as the source of truth. Publish normalised strategy events, for example:

- `OpenExposure`
- `IncreaseExposure`
- `ReduceExposure`
- `CloseExposure`

A versioned event should carry at least: `event_id`, `strategy_id`, `strategy_version`, `master_deployment_id`, `instrument`, `action`, `target_exposure`, `reference_price`, `occurred_at`, `expires_at` and correlation metadata.

For every follower, independently validate:

- Consent, subscription and strategy entitlement.
- Account connection and broker/prop-program automation permission.
- Instrument mapping and trading session.
- Available equity, margin, open exposure and follower risk budget.
- Contract size, volume step, minimum/maximum volume and price precision.
- Maximum slippage/deviation and event age.
- Kill-switch and strategy version status.

Follower execution is not guaranteed to match the master. Different balances, leverage, account rules, spreads, liquidity, prices, order constraints and timing produce different fills and returns. Report follower-specific outcomes, not copied master performance as if it were the follower's result.

Required controls include idempotent event processing, event expiry, duplicate suppression, per-follower kill switches, pause/resume, partial-failure handling, reconciliation and an auditable strategy-version/event history.

## 8. Broker and prop-firm integration candidates

The following names are **discovery candidates**, not a statement that every account is Open API enabled, automation permitted, or commercially approved. Platform availability, API access, third-party automation, copy-trading rules, country eligibility and commercial terms must be checked for the exact legal entity and account programme before onboarding.

### Retail Forex/CFD broker candidates

| Candidate | Planning status | What must be confirmed |
|---|---|---|
| Pepperstone | cTrader broker candidate | Legal entity, customer country, cTrader account availability, Open API authorisation and external automation policy |
| IC Markets | cTrader broker candidate | Entity and account type, API permissions, automation and copying terms |
| FP Markets | cTrader broker candidate; Open API/custom-app support has been publicly described | Exact entity, API application approval, permissions and account eligibility |
| FxPro | cTrader broker candidate | Entity, region, API availability and automation terms |
| BlackBull Markets | Candidate requiring direct confirmation | cTrader account availability by entity and Open API/automation permission |
| Fusion Markets | Candidate requiring direct confirmation | cTrader account availability by entity and Open API/automation permission |

### Prop-firm candidates

| Candidate | Planning status | Important caution |
|---|---|---|
| FTMO | cTrader programme candidate | Verify current programme, account type and external API/copy rules |
| The5ers | cTrader programme candidate | Verify current plan, fees, country eligibility and automation/copy rules |
| FundedNext | cTrader programme candidate | Public rules have distinguished cTrader from MetaTrader automation; some programmes may prohibit automated trading on cTrader. Treat as **not eligible until written approval** |
| FundingPips | Candidate requiring direct confirmation | Verify cTrader availability for the exact challenge and third-party API/copy permission |
| Alpha Capital Group | Candidate requiring direct confirmation | Verify cTrader availability, account programme and automation/copy policy |
| E8 Markets | Candidate requiring direct confirmation | Verify current cTrader programme and API/automation rules |
| Goat Funded Trader | Candidate requiring direct confirmation | Verify current cTrader programme and API/automation rules |
| The Trading Pit | Candidate requiring direct confirmation | Verify account type, region and third-party execution policy |
| Fintokei | Candidate requiring direct confirmation | Verify current platform/account rules and API permission |
| Instant Funding | Candidate requiring direct confirmation | Verify current cTrader availability and copy/automation policy |

### Mandatory provider qualification checklist

A provider is not "integrated" merely because it offers cTrader. Record evidence for each exact broker legal entity/programme:

- [ ] cTrader account is currently offered for the user's country.
- [ ] cTrader Open API access is available for the account type.
- [ ] EdgeNest's registered application can be approved and used with that account.
- [ ] OAuth and required scopes are permitted.
- [ ] External automated trading through a third-party application is permitted.
- [ ] Copy trading / signal replication is permitted, including across accounts where relevant.
- [ ] Prop-firm consistency, latency, news, HFT, EA/bot and account-sharing rules are understood.
- [ ] Commercial referral/rebate terms are separately documented; platform access does not imply commission rights.
- [ ] Written provider confirmation and a dated policy link are stored in the provider compatibility record.

A prop firm may offer cTrader while prohibiting third-party automated execution or copy trading. Such an account may be usable for read-only analytics but must be blocked from EdgeNest execution unless the relevant rules explicitly permit it.

## 9. Strategy publishing and marketplace alignment

The strategy model is **first-party and, later, approved third-party**.

### First-party phase

EdgeNest researches, validates and operates its own strategies. Every strategy has a version, supported instruments/venues, risk profile, runtime requirements and clear performance classification.

### Third-party phase

Approved quant developers may publish strategies only after the platform has tenant isolation, sandboxing, resource limits, secret isolation, review, entitlement, monitoring and revocation controls.

Strategies must:

- Emit canonical strategy events or `TradeIntent` only.
- Never receive customer broker credentials or direct venue access.
- Never call OMS/adapter APIs outside the authorised runtime boundary.
- Run with CPU/memory/time/network restrictions and per-strategy risk budgets.
- Be versioned, reviewed, suspendable and revocable.
- Report backtest, paper and live performance separately, net of relevant fees/slippage/funding where applicable.

Do not distribute proprietary strategy source code to subscribers unless that is an explicit product decision.

## 10. Commercial model

Potential revenue streams, subject to commercial and regulatory review:

1. Subscription to first-party strategies.
2. Subscription to centrally operated copy strategies.
3. Approved third-party marketplace revenue share.
4. Broker/exchange referral or volume rebates under written partner agreements.
5. Premium portfolio, risk, journal and execution analytics.

Illustrative marketplace split discussed: 70% strategy provider / 30% EdgeNest. This is a product hypothesis, not a signed commercial term. Subscription prices and revenue projections must be validated with customer research and unit economics.

Do not launch performance fees until jurisdiction-specific legal review, fee calculation, high-water-mark and loss-recovery rules, disclosure and accounting are settled. Never guarantee trading returns.

## 11. Infrastructure and operations

cTrader removes the need to automate a desktop terminal for each cTrader account; it does not remove EdgeNest infrastructure.

Minimum always-on services:

- EdgeNest API/authentication.
- OAuth callback and token lifecycle service.
- cTrader connection/session workers.
- Strategy runtime and event publisher.
- Copy engine and follower allocator (when launched).
- Risk engine and OMS.
- Persistence and event/audit store.
- Reconciliation and recovery workers.
- Observability, alerting and operator controls.

Start with a modular Rust monolith/workspace and a small number of supervised workers. Do not introduce Kafka/Redpanda or split every domain into a microservice before throughput and isolation needs justify it. PostgreSQL remains durable financial truth; Redis may be used for ephemeral coordination/cache, not as the sole order ledger. Use an outbox or equivalent durable event-publishing pattern where database commits and event delivery must remain consistent.

Operational requirements:

- Per-account connection isolation and bounded concurrency.
- Shared market-data subscriptions/caching where provider terms and semantics allow.
- Request queues, rate-limit awareness, backpressure and retry-after handling.
- Exponential backoff with jitter for reconnects; no retry of ambiguous order submits without reconciliation.
- Health/readiness separate from simple socket connectivity.
- Graceful shutdown and restart recovery.
- Metrics for connection uptime, token refresh failures, API latency, throttling, event lag, unknown orders, reconciliation breaks and per-account execution outcomes.
- Runbooks for provider outage, OAuth revocation, credential compromise, rate-limit exhaustion and reconciliation incidents.

## 12. Phased implementation roadmap

### Phase 0 — Decision and provider validation

- [ ] Reconcile cTrader priority with the current MT5-first repository roadmap and QOS gates.
- [ ] Register EdgeNest's cTrader Open API application and obtain required approval.
- [ ] Review current Open API docs, terms, supported scopes, rate limits and message schemas.
- [ ] Obtain demo accounts from one retail broker and, separately, one prop firm only if rules allow.
- [ ] Obtain written answers on external automation and copy trading from target providers.
- [ ] Define supported cTrader account types and initial country/region scope.

**Exit:** approved app, demo credentials, documented permissions and a signed-off adapter scope.

### Phase 1 — Read-only Rust connectivity proof of concept

- [ ] Implement OAuth authorisation callback and secure token storage.
- [ ] Connect to cTrader demo Open API.
- [ ] Resolve authorised accounts and verify immutable account identity.
- [ ] Fetch account snapshot and account metadata.
- [ ] Fetch symbols/instrument specifications.
- [ ] Subscribe to supported market data and track freshness/sequence.
- [ ] Fetch open positions, orders and available history.
- [ ] Implement connection health, rate limiting and reconnect.
- [ ] Test token refresh, revocation and process restart.
- [ ] Persist read-only evidence and audit records.

**Exit:** repeatable read-only demo operation with correct identity, fresh data, safe reconnect and no secrets in logs.

### Phase 2 — Adapter contract and deterministic tests

- [ ] Map cTrader types to canonical domain types.
- [ ] Implement capability discovery and explicit unsupported-feature behavior.
- [ ] Add adapter contract tests using fixtures/simulator.
- [ ] Test duplicate events, out-of-order events, stream gaps and reconnect snapshots.
- [ ] Test decimal precision, volume steps, minimum volume and symbol mapping.
- [ ] Test rate-limit/backpressure behavior and provider error taxonomy.
- [ ] Add observability and operational runbooks.

**Exit:** adapter passes the shared venue contract and failure-injection suite.

### Phase 3 — Controlled demo execution

Only after the repository's risk, OMS, dispatch, security and reconciliation release gates pass:

- [ ] Submit a demo market order with stable client-order ID.
- [ ] Submit a supported pending order.
- [ ] Test modify/cancel semantics and confirm terminal state from broker evidence.
- [ ] Capture partial fills and order/fill event ordering.
- [ ] Simulate timeout after request dispatch; prove unknown-state reconciliation.
- [ ] Test duplicate request and duplicate event handling.
- [ ] Reconcile orders, deals, positions and account state after restart.
- [ ] Run a small, controlled demo strategy through the existing Rust risk/OMS path.

**Exit:** no duplicate exposure in failure tests; every order is accounted for or explicitly unknown; reconciliation evidence is reviewed.

### Phase 4 — Multi-account and follower execution

- [ ] Connect multiple independently authorised demo accounts.
- [ ] Prove tenant/account isolation.
- [ ] Implement account-specific sizing and policy checks.
- [ ] Implement strategy-event copy pipeline and follower-specific risk allocation.
- [ ] Test partial success, account disconnect, insufficient margin, symbol mismatch and event expiry.
- [ ] Implement per-follower pause, kill switch and reconciliation.

**Exit:** independent follower outcomes and safe recovery under partial failures.

### Phase 5 — Limited external beta

- [ ] Complete security, privacy, legal and provider contractual review.
- [ ] Publish API docs and supported broker/account matrix.
- [ ] Add user consent, audit/export and support processes.
- [ ] Define incident response, operational SLOs, backups and disaster recovery.
- [ ] Enable only explicitly approved demo or pilot accounts.
- [ ] Require separate approval before any live execution rollout.

**Exit:** documented approval and monitored pilot; no automatic promotion from demo to live.

### Phase 6 — Marketplace and commercial expansion

- [ ] Add provider onboarding, strategy review and version approval.
- [ ] Add subscription entitlements, metering and billing.
- [ ] Add provider payout/revenue-share accounting.
- [ ] Add broker attribution only under signed agreements.
- [ ] Add more cTrader brokers and eligible prop programmes based on verified demand.
- [ ] Add MT5 and crypto adapters without changing strategy/risk/OMS contracts.

**Exit:** reproducible provider governance, auditable revenue records and adapter conformance for each added venue.

## 13. Non-negotiable engineering and safety rules

1. Strategy code emits intents/events; it does not submit orders.
2. Risk authorization precedes every order and is evaluated independently per account.
3. The OMS is the only path to venue execution.
4. Venue adapters translate and report; they do not make risk policy.
5. Unknown execution outcomes remain unknown until reconciled.
6. Never blindly retry a potentially dispatched order.
7. Broker state is authoritative for broker orders, fills, positions and account state.
8. Financial values use exact decimal domain types and decimal-string wire formats.
9. Stale market/account/instrument data blocks new exposure.
10. Customer API credentials and OAuth tokens never enter strategy payloads or frontend code.
11. No withdrawal/transfer scope for trading connections.
12. Demo, paper and live are separate environments and permissions.
13. No product-specific execution bypass; every EdgeNest product reuses shared account, risk, OMS, adapter, persistence and reconciliation services.
14. Prop-firm rules are enforced per programme; cTrader availability is not proof of automation permission.
15. Backtests, paper results and live results are labelled separately. No guaranteed-return claims.
16. A green CI run or successful API handshake is not production-readiness evidence.

## 14. Provider compatibility record template

Create one record per broker legal entity and prop-firm programme. Do not store a generic provider-level "supports cTrader" boolean.

| Field | Description |
|---|---|
| Provider and legal entity | Exact regulated/contracting entity |
| Country/region | Customer's eligible country |
| Account/programme | Retail, demo, challenge, funded, etc. |
| Platform | cTrader account availability |
| Open API | App access and account authorisation evidence |
| Automation | External third-party automated trading permission |
| Copy trading | Cross-account and external copy permission |
| Scopes | Approved OAuth scopes |
| Restrictions | News, HFT, latency, VPS, EA/bot, consistency rules |
| Commercial terms | Referral/rebate agreement, if any |
| Evidence | Official URLs, written provider response and date checked |
| EdgeNest status | `Unknown`, `ReadOnlyApproved`, `DemoTradingApproved`, `LivePilotApproved`, `Blocked` |
| Reviewer | Person approving the compatibility record |

## 15. Definition of done

The cTrader integration is not complete when the API connects. It is complete for a given account/programme only when:

- The account owner has authorised EdgeNest and can revoke it.
- Account identity and tenant ownership are verified.
- Provider rules permit the intended use.
- Required account/instrument data is fresh and correctly mapped.
- Adapter contract tests and failure-injection tests pass.
- Risk, OMS, idempotency and reconciliation are proven end to end.
- Unknown/partial/rejected outcomes are represented honestly.
- Security and operational controls are reviewed.
- Demo/live permission is explicitly granted through the applicable release process.

**Guiding principle:** one EdgeNest execution platform, multiple venue adapters, one risk authority, one auditable source of financial truth.

## 16. Repository audit and initial implementation decision (2026-12-06)

This section records the first direct audit of the current repository and supersedes any generic assumption that a cTrader adapter can immediately be plugged into the current execution path.

### Current repository constraints

The current source has the following verified properties:

- `crates/venue-connectors/src/adapter.rs` defines a deliberately read-only `VenueAdapter`.
- Simulated execution is separated behind `SimulationExecutionAdapter` and a private sealed trait. A broker-backed adapter must not implement that simulation-only capability.
- `VENUE_ADAPTER_CONTRACT.md` identifies missing shared surfaces including capability discovery, health/readiness, instrument specifications, event streaming and reconciliation snapshots.
- `RULES.md` requires risk-before-execution, stable idempotency, exact decimals, fail-closed freshness, explicit unknown outcomes and no credential leakage.
- `ROADMAP.md` currently records QOS-015C as in progress / deployment NO-GO. Later MT5 managed-host, demo-conformance and recovery/security gates are blocked.
- `docs/EDGENEST_PLATFORM.md` describes MT5 managed connectivity as the current delivery sequence.

**Consequence:** begin cTrader with a separate read-only demo connector and provider-validation work. Do not add broker order submission, alter the simulation-only trait, bypass the Rust risk/OMS boundary, or silently reorder the existing MT5/QOS roadmap. Any later shared live-execution contract requires its own reviewed design and release gate.

### Python SDK decision and maintenance caveat

Use Spotware's official Python SDK for the first isolated read-only proof of concept, subject to a dependency review.

- Package: `ctrader-open-api` (import package: `ctrader_open_api`).
- The SDK uses Twisted and asynchronous TCP; the official Python SDK does not support the WebSocket standard.
- The Open API itself supports TCP and WebSocket, and its messages are language-neutral.
- Initial research found PyPI `0.9.2` as the latest non-yanked release (published 2024-06-26); `0.9.3` is yanked. This is a material maintenance/security-review concern, not a reason to assume the package is unsafe or abandoned.
- Pin the SDK in an optional dependency extra, keep it isolated, inspect transitive dependencies and security advisories, and test it against the currently supported Python runtime and current cTrader message definitions before enabling it in a deployment.

If the official Python SDK proves incompatible or unmaintained for our requirements, alternatives are:
1. Keep Python but implement the documented JSON protocol over a supported transport with a carefully tested client.
2. Implement the cTrader Protobuf/JSON protocol in Rust behind the same adapter boundary.

Do not choose Rust solely for performance before measuring a real bottleneck. Do not let the SDK's Twisted reactor leak across the Rust service boundary.

### Initial package

The first package lives under `adapters/ctrader-python/`. Its initial scaffold is intentionally limited to:

- Demo-only configuration guard.
- Optional, exactly pinned SDK extra.
- Tests for required settings and live-mode rejection.
- Documentation of the current non-functional scaffold and next steps.

It does **not** yet implement OAuth, connect to cTrader, ingest account data, or submit trading operations. Those are subsequent tasks under GitHub issue #219.

### First implementation issue

Track Phase 0–1 in [GitHub issue #219](https://github.com/apostleoffinance/event-driven-trading-rs/issues/219). The first acceptance target is a repeatable, read-only cTrader demo connection with verified account identity, fresh account/instrument/quote data, safe heartbeat/reconnect/token refresh, redacted logs and versioned read-only events.

No live account, order placement, order modification, cancellation, position closing or copy trading is in scope for this phase.
