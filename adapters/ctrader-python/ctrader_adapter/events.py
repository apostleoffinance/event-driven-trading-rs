"""Versioned, account-scoped read-only event envelopes for Rust ingestion."""
from __future__ import annotations

from datetime import datetime, timezone
from typing import Any
from uuid import uuid4

SCHEMA_VERSION = 1
ALLOWED_TYPES = {"account.snapshot", "instrument.snapshot", "market.quote", "market.candle", "journal.execution_history"}


def event_envelope(event_type: str, account_id: int, provider_symbol: str,
                   occurred_at_ms: int, payload: dict[str, Any], *, event_id: str | None = None) -> dict[str, Any]:
    if event_type not in ALLOWED_TYPES:
        raise ValueError("unsupported read-only event type")
    if account_id <= 0 or not provider_symbol.strip() or occurred_at_ms <= 0:
        raise ValueError("event identity and timestamp are required")
    if not isinstance(payload, dict):
        raise ValueError("event payload must be an object")
    return {
        "schema_version": SCHEMA_VERSION,
        "event_id": event_id or str(uuid4()),
        "event_type": event_type,
        "provider": "ctrader",
        "environment": "demo",
        "account_id": str(account_id),
        "instrument": provider_symbol,
        "occurred_at": datetime.fromtimestamp(occurred_at_ms / 1000, tz=timezone.utc).isoformat(),
        "occurred_at_ms": occurred_at_ms,
        "read_only": True,
        "payload": payload,
    }
