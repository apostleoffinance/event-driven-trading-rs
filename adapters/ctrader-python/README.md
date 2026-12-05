# EdgeNest cTrader Python connector (read-only scaffold)

This package is the isolated Python-side transport adapter for the cTrader Open API proof of concept.

**Current status: scaffold only. It does not connect to cTrader yet and cannot place, modify or cancel orders.**

## Why Python

Spotware publishes an official Python SDK, installed as `ctrader-open-api`. It uses Twisted and asynchronous TCP. The Python SDK does not support the WebSocket standard, although the Open API itself supports TCP and WebSocket transports.

The latest non-yanked PyPI release found during initial research is `0.9.2`, published 2024-06-26; `0.9.3` is yanked. Therefore the SDK is isolated behind this package and pinned as an optional extra, not installed by default. Before enabling it, review dependency health, transitive dependencies, Python compatibility, protobuf compatibility and security advisories.

Install the scaffold and tests:

```bash
python -m venv .venv
source .venv/bin/activate
python -m pip install -e ".[test]"
pytest
```

Install the SDK only after the compatibility review:

```bash
python -m pip install -e ".[ctrader-sdk,test]"
```

## Safety boundary

- Demo environment only. Configuration rejects any environment other than `demo`.
- No live endpoint configuration.
- No order submission, modification, cancellation or position-closing methods.
- No strategy logic or risk decisions.
- No broker credentials, OAuth tokens or client secrets in source control.
- Future account/quote events must be schema-versioned, tenant/account-scoped, timestamped and decimal-safe.
- Rust remains authoritative for domain state, risk authorization, OMS, persistence and reconciliation.

## Planned implementation sequence

1. Confirm Spotware application approval and a cTrader demo account.
2. Validate the pinned SDK in a clean environment and document its dependency/security review.
3. Implement application authentication and read-only account authorisation.
4. Implement account list, account snapshots, symbol metadata and quote subscriptions.
5. Add heartbeat, throttling, reconnect and token refresh.
6. Emit versioned read-only events to a separately reviewed Rust ingestion boundary.
7. Add deterministic tests for disconnects, stale data, duplicate/out-of-order messages and account identity mismatches.

See [CTRADER_INTEGRATION_JOURNEY.md](../../docs/CTRADER_INTEGRATION_JOURNEY.md) and GitHub issue #219.
