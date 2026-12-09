# EdgeNest Advanced Trading Terminal — Product & Technical Implementation Plan

**Status:** Approved implementation baseline for phased delivery  
**Product scope:** Analysis-first, multi-asset, modular trading terminal  
**Primary repository:** `apostleoffinance/event-driven-trading-rs`  
**Related decision record:** [cTrader Integration Journey](./CTRADER_INTEGRATION_JOURNEY.md)  
**Safety authority:** `RULES.md`, existing QOS gates, venue adapter contract and platform roadmap remain authoritative.

## 1. Product objective

Build an advanced, comfortable and customisable trading terminal that combines professional chart analysis, market monitoring, research intelligence and read-only portfolio visibility.

The terminal is an EdgeNest-owned product experience. It must not be a thin wrapper around the cTrader UI or depend on cTrader-specific chart components.

Users must be able to:
- add and remove available terminal modules;
- resize and rearrange modules;
- save multiple workspaces and switch between them;
- configure charts, indicators, drawing tools and watchlists;
- retain layouts and research across refreshes and supported devices;
- distinguish live, delayed, demo, stale and unavailable data clearly.

The first release is analysis-first and read-only. No order submission, modification, cancellation, position closing, copy trading or live trading permission is introduced by this plan.

## 2. Existing repository baseline (verified during plan creation)

The repository already contains meaningful foundations. The terminal programme must extend them rather than create parallel implementations.

| Existing surface | Verified baseline | Implication |
|---|---|---|
| Market-data service | `crates/market-data`, read-only candle API and provider/instrument registry | Extend the existing service and contracts |
| Candle endpoint | `GET /api/v1/market-data/candles`, instrument/timeframe/provider selection, freshness and classification | Keep the frontend provider-neutral |
| Existing providers | demo, Binance public, MT5 bridge placeholder, BiQuote live feed | Do not describe all providers as production-ready |
| cTrader | `adapters/ctrader-python` demo-only scaffold | OAuth and authenticated demo data ingestion remain separate work |
| Chart frontend | `MarketAnalysisChart` uses Lightweight Charts | Extend current chart component and avoid a second chart engine |
| Current chart features | Candles, M1–W1 timeframes, volume, SMA overlay, provider selection and existing drawing component integration | Audit current controls before duplicating features |
| Frontend stack | Next.js 15, React 19, TypeScript, TanStack Query, Lightweight Charts 4.2.x, ECharts | Retain existing stack |
| Design system | `DESIGN.md`: Inter UI, DM Mono financial values, calm dark surfaces, restrained blue, green/red semantic use | Follow existing EdgeNest visual language |
| API boundary | Market-data API is separate from browser and PostgreSQL; market-data routes are read-only | Browser must not connect directly to provider sockets or databases |

Important limitations already documented:
- MT5 candle history is not implemented in the current bridge.
- BiQuote is an external read-only feed, not the trader's broker quote; it must not be used for execution, accounting, sizing or reconciliation.
- Binance provider availability and real-exchange verification must be represented honestly.
- The cTrader Python package is a scaffold, not a working authenticated connection.
- Current market-data frontend is a Market Data page, not yet a complete modular terminal workspace.

## 2.1 Phase 0 audit findings

The deeper frontend audit confirmed these implementation details:

- `MarketChartDrawings` already supports selection, horizontal rays, vertical lines, trendlines, rectangles/zones, parallel channels, Fibonacci, long/short position drawings, undo/redo, styling, visibility/locking and drawing templates.
- Drawings and drawing templates currently persist in browser `localStorage`, keyed by instrument/timeframe. This is useful for a local prototype but does not provide account-level cloud sync, multi-device restoration, conflict handling or workspace-level ownership.
- `MarketAnalysisChart` currently owns symbol/timeframe/provider/volume/SMA state locally. It uses TanStack Query for provider, instrument and candle data.
- `OrganizationProvider` already persists selected organization and workspace identifiers in browser storage and clears workspace selection when the organization changes. This is identity/context persistence, not a terminal-layout persistence API.
- The current `/market-data` route is a Market Data page with a chart and provider registry, not yet a full terminal shell or module canvas.
- Existing chart drawing templates are local browser templates; do not confuse them with cloud-saved terminal workspaces.

**Implementation consequence:** Phase 3 must not stop at localStorage. Use local state for responsive interaction/drafts, but make the authenticated backend the durable source of truth for named layouts, module configuration and saved research. Keep localStorage as a carefully scoped cache/recovery mechanism only.

## 3. Product information architecture

### Main terminal shell
- Global instrument/search bar
- Workspace selector
- Market/session context and feed-status indicator
- Main navigation and user preferences
- Customise terminal action

### Core workspaces
1. **Terminal Overview** — configurable dashboard modules.
2. **Charts** — focused charting workspace with multi-chart support.
3. **Watchlists** — user-defined instrument collections.
4. **Market Intelligence** — news and research.
5. **Economic Calendar** — event schedule and chart markers.
6. **Market Screener** — instrument discovery and filters.
7. **Portfolio & Risk** — read-only connected-account monitoring.
8. **Research Library** — saved layouts, chart snapshots, drawings and trade ideas.

### Module catalogue (initial)
- Advanced Chart
- Market Overview
- Watchlists
- Economic Calendar
- Market Intelligence
- Market Screener
- Market Heatmap
- Price Alerts
- Open Positions (read-only)
- Portfolio & Risk (read-only)
- Trading Journal
- Research Ideas

A module being hidden from a user's workspace must not delete its data, saved configuration or source records.

## 4. Technical architecture

```text
EdgeNest Terminal (Next.js)
  |-- Workspace / Module Registry
  |-- Chart Workspace
  |     |-- Lightweight Charts renderer
  |     |-- Indicator calculation + configuration
  |     |-- Drawing / annotation model
  |     |-- Multi-chart coordination
  |-- Watchlists / Screener / Research UI
  |-- Market Intelligence / Calendar UI
  |
Versioned EdgeNest APIs
  |-- Workspace & Research API
  |-- Market Data API
  |-- Account / Portfolio read APIs
  |
Rust services
  |-- Market Data Service + provider adapters
  |-- Instrument Registry / Normalisation
  |-- Account & Portfolio read models
  |-- Persistence / events
  |
Providers
  |-- cTrader Open API (demo-first, read-only)
  |-- BiQuote (external read-only feed)
  |-- Binance public market data
  |-- MT5 bridge (capability only when implemented and verified)
```

### Architectural rules
- EdgeNest owns the chart experience, workspace model, saved research and canonical instrument identity.
- Providers supply data; they do not own user chart layouts or drawings.
- The frontend consumes versioned APIs. It does not connect directly to cTrader, broker sockets, PostgreSQL or bridge daemons.
- Use provider capability discovery. Never assume a provider supports a symbol, timeframe, history depth or streaming mode.
- Keep data provenance, classification, freshness, timestamps and provider identity visible and queryable.
- Chart numeric values may use JavaScript numbers for rendering; authoritative financial/accounting values remain exact decimal strings / Rust Decimal / PostgreSQL NUMERIC.
- A chart feed is not automatically an execution quote. Explicitly separate analytical feeds from broker/account-specific prices.
- Keep cTrader's Python/Twisted transport isolated until its SDK/runtime and security review is complete. Rust remains authoritative for canonical platform state.
- No trading operations are added to the terminal's read-only APIs.

## 5. Implementation phases

### Phase 0 — Product and architecture foundation
**Goal:** agree contracts and map current code before adding parallel systems.

Work:
- Maintain this plan as the terminal programme source of truth.
- Audit existing MarketAnalysisChart and MarketChartDrawings controls and interaction contracts.
- Define canonical instrument, candle, quote, provider capability and freshness types.
- Define workspace, layout, module, chart-layout, indicator-config and drawing-object schemas.
- Define read-only terminal API contracts and ownership boundaries.
- Reconcile cTrader market-data milestones with issue #219 and existing QOS roadmap.
- Record explicit gaps, owners and acceptance criteria.

Acceptance:
- Existing chart/data code and design system are mapped.
- No duplicate chart renderer or provider client is introduced.
- Workspace schema supports user/tenant scoping and versioning.
- Read-only and provider provenance rules are explicit.

### Phase 1 — Market-data foundation and cTrader demo data
**Goal:** reliable provider-neutral history and quote data.

Work:
- Complete provider capability and health/freshness contracts.
- Add historical candle and streaming quote contracts with provider/source metadata.
- Validate cTrader SDK/runtime/protobuf dependency and security posture.
- Complete OAuth and demo-only account authorisation in the isolated connector.
- Retrieve account identity, symbols, historical candles and live bid/ask quotes where API capability permits.
- Normalise cTrader payloads into EdgeNest canonical types without losing decimal precision.
- Add heartbeat, reconnect, throttling, backpressure, token refresh and redacted logs.
- Keep non-cTrader providers and existing routes backward compatible.

Acceptance:
- Authenticated demo identity is verified.
- A supported cTrader instrument returns historical candles and a fresh quote with source, timestamp and freshness metadata.
- Disconnect/reconnect and stale/unavailable paths are tested.
- No live account or trading operation is possible.
- Provider failure never silently falls back to unrelated instrument data.

### Phase 2 — Advanced charting
**Goal:** make the chart a professional analysis surface.

Work:
- Extend existing Lightweight Charts integration rather than replacing it.
- Chart types: candles, bars, line, area and Heikin Ashi where data supports conversion.
- Timeframe and history-range controls driven by provider capabilities.
- Crosshair, pan, zoom, fit-content, price scale and time scale controls.
- Volume pane and configurable chart panes.
- Indicator registry and settings for SMA, EMA, RSI, MACD, Bollinger Bands, ATR, VWAP and volume.
- Drawing objects: horizontal/vertical lines, trendlines, rays, rectangles, text, Fibonacci retracement and channels.
- Undo/redo, select/move/delete, lock/hide and style controls for drawings.
- Event/news markers with accessible details.
- Full-screen and responsive chart layouts.

Acceptance:
- Chart controls work with real API candle data and display provider/freshness status.
- Indicators are deterministic and covered by calculation tests.
- Drawing objects can be created, edited, removed and serialised.
- Chart state is not lost when data refreshes or components re-render.
- No execution or order-entry action is introduced.

### Phase 3 — Modular terminal and workspace persistence
**Goal:** user-defined terminal composition.

Work:
- Module catalogue with add/remove and module settings.
- Grid layout with resizing and drag/reorder.
- Multiple named workspaces per user.
- Starter templates: Clean Desk, Day Trader, Swing Trader, Research Desk and Portfolio Monitor.
- Persist module configuration and layout version.
- Restore last active workspace after reload/login.
- Cloud sync across devices through authenticated user-scoped APIs.
- Local draft recovery when network is unavailable; explicit sync/conflict state.
- Accessible keyboard controls and responsive small-screen behavior.

Acceptance:
- Users can add, remove, resize and rearrange supported modules.
- Workspace survives refresh and sign-in on another device.
- Removing a module does not delete its saved research/configuration.
- Invalid or old layout versions migrate safely or fall back without data loss.

### Phase 4 — Market research and discovery
**Goal:** connect charts to market context.

Work:
- Watchlists and symbol groups.
- Screener filters and sortable results.
- Heatmaps and relative-strength views.
- Economic calendar and event impact.
- News ingestion, relevance and source attribution.
- News/event markers on charts.
- Price and condition alerts.
- Saved ideas, notes and chart snapshots.

Acceptance:
- User preferences and watchlists persist.
- All news/events show source and timestamp.
- Alert delivery is deduplicated and observable.
- Market data and news are clearly distinguished from broker execution data.

### Phase 5 — Portfolio and risk intelligence
**Goal:** read-only cross-account situational awareness.

Work:
- Account connection and status overview.
- Open positions/orders and supported trade history.
- Balance, equity, margin and exposure.
- Account and portfolio selectors.
- Currency conversion with source, freshness and assumptions.
- Drawdown and risk summaries.
- Links into existing journal and analytics capabilities.

Acceptance:
- All account data is tenant-scoped and read-only.
- Aggregations preserve account currency and conversion provenance.
- Missing/stale data is visible and never silently treated as zero.
- Existing risk, journal and financial calculations are reused rather than reimplemented in the terminal.

### Phase 6 — Professional capabilities
**Goal:** advanced workflows after core charting and persistence are reliable.

Work:
- Multi-chart grids with linked symbol/timeframe/crosshair controls.
- Historical replay where provider data depth and licensing permit.
- Strategy overlays and backtest-result visualisation.
- Custom indicator extension model; assess sandboxing, resource limits and permissions before scripting.
- Advanced alert conditions and notification routing.
- Shareable research/workspace snapshots with explicit privacy controls.
- Optional collaborative research features.

Acceptance:
- Each feature has independent performance, permission and data-provenance tests.
- Replay is clearly historical/simulated and cannot dispatch orders.
- User-authored code cannot access secrets, arbitrary network or execution APIs.

### Phase 7 — Beta hardening and release
**Goal:** stable, secure, supportable delivery.

Work:
- Performance budgets for chart rendering, module count and data refresh.
- Browser/device accessibility and responsive tests.
- Tenant isolation and authorization review.
- Provider outage, stale feed, reconnect and rate-limit tests.
- Data licensing, broker/provider terms and commercial review.
- Observability, audit and support runbooks.
- Controlled beta, feedback and rollback.

Acceptance:
- Release checklist and rollback are approved.
- No critical security or data-integrity issues remain.
- Feed status and market-data disclaimers are accurate.
- No change weakens MT5/QOS gates or authorises live execution.

## 6. Initial delivery slices

Do not attempt all phases in one branch. Deliver small, reviewable vertical slices:

1. **Terminal foundation PR:** architecture/schema/API contracts and audit; no provider or execution changes.
2. **Market-data contract PR:** capability/freshness/quote model and tests, backward compatible.
3. **cTrader demo data PR:** OAuth and read-only demo history/quotes, linked to issue #219.
4. **Chart workspace PR:** chart controls, indicator registry and drawings on existing chart.
5. **Workspace persistence PR:** module catalogue, saved layouts and user-scoped persistence.
6. **Research modules PRs:** watchlist, calendar, news, screener and alerts independently.
7. **Portfolio modules PRs:** read-only account and risk views using shared services.

Each PR must identify scope, tests, data classification, security boundary, migrations and rollback. No broad unrelated refactors.

## 7. First implementation slice — start here

The immediate next slice is Phase 0 audit and contract design, followed by the first chart/workspace vertical slice.

Before implementation:
1. Inspect the complete existing chart component, drawing component and chart styles.
2. Identify existing drawing persistence (if any) and whether chart state is local-only.
3. Inspect frontend authentication/user identity and existing persistence patterns.
4. Inspect Rust market-data provider traits and tests before changing contracts.
5. Record exact files and current behaviors in the PR description.

First coding target after this audit:
- introduce typed workspace/module/layout models;
- implement a versioned, user-scoped persistence contract;
- add module catalogue interactions to the real terminal route;
- preserve existing Market Data route and provider behavior;
- avoid placeholder widgets that imply data is available when it is not.

## 8. Explicit non-goals

- Replacing TradingView or embedding the cTrader UI.
- Treating cTrader as the only market-data provider.
- Importing Pine Script as if it were natively supported.
- Adding broker order entry or execution controls in the read-only terminal.
- Using an external chart feed for accounting, risk sizing, execution or reconciliation.
- Reordering or bypassing existing MT5/QOS release gates.
- Claiming a provider, feature or endpoint is implemented before code and tests verify it.
