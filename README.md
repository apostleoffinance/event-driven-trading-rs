# EdgeNest / Quant OS — Trading Infrastructure Platform

Rust modular monolith for systematic trading infrastructure. EdgeNest is being built as both a trader-facing dashboard and a developer-facing trading API, sharing account connectivity, risk authorization, order management, venue adapters and reconciliation. The dashboard is one client of the platform, not the execution authority.

> Migrating from a paper-trading demo into production-oriented quantitative infrastructure.  
> Baseline tag: `v0.1-paper-engine` · Branch: `refactor/trading-infrastructure`

## Workspace

```text
crates/
  domain/           # shared trading primitives (Phase 1)
  events/           # typed async events over Tokio mpsc (Phase 2)
  strategy-runtime/ # Strategy trait + intent worker (Phase 3)
  risk-engine/      # deterministic pre-trade risk (Phase 4)
  account-engine/   # account registry + state (Phase 5)
  execution-engine/ # OMS lifecycle + idempotency (Phase 6)
  venue-connectors/ # VenueAdapter + SimulatedVenue + PropVenue (Phases 7/11)
  persistence/      # PostgreSQL / SQLx (Phase 8)
  trading-runtime/  # continuous MarketData → Position loop (Phase 9)
  reconciliation/   # internal vs venue compare, alert-only (Phase 10)
  intent-bridge/    # Python TradeIntent NDJSON → Rust pipeline
  event-trading/    # legacy paper engine (preserved)
strategies/
  python/           # Python strategies (primary) → TradeIntent JSON
  mean-reversion/   # Rust reference strategy (legacy Phase 3)
docs/
  architecture/
  migration/
  contracts/        # cross-language JSON schemas
```

## Quick start (legacy paper engine)

```bash
cargo run -p event-trading
cargo test --workspace
cargo run -p event-trading --bin test_all_exchanges
```

## Python strategy → Rust execution

```bash
cd strategies/python && python3 -m venv .venv && source .venv/bin/activate && pip install -e .
python -m trading_strategies.mean_reversion --prices 100,100,100,90 \
  | cargo run -p intent-bridge -- --venue prop
```

## Principles

See **[`docs/architecture/CONSTITUTION.md`](docs/architecture/CONSTITUTION.md)** for the full
Trading Systems Engineering Constitution (absolute rules).

1. Strategy emits **TradeIntent** — never submits orders (**Python** strategies)
2. Risk Engine owns account limits / sizing / kill switches (**Rust**)
3. **Account ≠ Venue**
4. Events are immutable facts over in-process async channels (`crates/events`)
5. Money is `Decimal` / NUMERIC / string wire — never floating-point financial state
6. Ambiguous venue outcomes → `OrderStatus::Unknown` (reconcile; do not guess Failed)
7. Stale / gapped market data blocks new strategy risk (fail closed)

See `docs/migration/AUDIT.md` and `docs/architecture/{DOMAIN,EVENTS,STRATEGY,STRATEGY_BRIDGE,RISK,ACCOUNT,EXECUTION,VENUE,PERSISTENCE,RUNTIME,RECONCILIATION,CONSTITUTION}.md`.

### PostgreSQL (Phase 8)

```bash
docker compose up -d
export DATABASE_URL=postgres://trading:trading@127.0.0.1:15432/trading
cargo test -p persistence
```

## EdgeNest Platform Direction

- **Trader product:** connect eligible accounts, submit one trade request, and inspect independently evaluated and reconciled account outcomes.
- **Developer product:** expose versioned, tenant-scoped REST and event-stream APIs so external applications can use EdgeNest without using its frontend.
- **Connectivity infrastructure:** the existing delivery gates in `docs/EDGENEST_PLATFORM.md` and `ROADMAP.md` continue to govern the managed MT5 milestone. The cTrader Open API direction, adapter design, provider qualification and phased integration plan are documented in [`docs/CTRADER_INTEGRATION_JOURNEY.md`](./docs/CTRADER_INTEGRATION_JOURNEY.md). Reconcile implementation sequencing explicitly before changing existing QOS gates; this document does not waive them.
- **Shared safety boundary:** the Rust risk engine, OMS, adapter capability checks and reconciliation remain authoritative. A successful API response or socket write is not proof of a broker fill.
- **Current status:** the developer API and managed gateway are target architecture, not a claim that public API endpoints or production connectivity are already implemented. See [`docs/EDGENEST_PLATFORM.md`](./docs/EDGENEST_PLATFORM.md) for the platform build guide, plus [`PRD.md`](./PRD.md), [`ARCHITECTURE.md`](./ARCHITECTURE.md), and [`ROADMAP.md`](./ROADMAP.md).

## Quant OS Frontend

Operational PAPER console (mock-first) lives under [`frontend/`](./frontend/README.md).

```bash
cd frontend && npm install && npm run dev
```

See also `docs/frontend-api-contract.md`.

## License

MIT

### Shared infrastructure across EdgeNest products

All EdgeNest products reuse one shared platform foundation for account connectivity, managed MT5 gateways, tenant security, account and event data, risk authorization, order management, venue adapters, persistence and reconciliation. Product definitions and scope remain unchanged; this is an architectural rule that prevents each product from building its own broker connection or execution backend. Read-only products consume shared account/trade events, while any product that can create exposure must use the same risk and OMS boundary. The target user experience does not require attaching an EA to a chart or managing a personal terminal host. This is target architecture, not a claim that gateway provisioning or every product integration is already complete. See docs/EDGENEST_PLATFORM.md.

