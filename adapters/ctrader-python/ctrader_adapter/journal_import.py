"""Bridge cTrader read-only history events into the authenticated Journal API contract."""
from __future__ import annotations

from typing import Any


def execution_import_request(
    journal_account_id: str,
    event: dict[str, Any],
    expected_ctrader_account_id: int,
) -> dict[str, Any]:
    """Validate a complete cTrader demo history event and build API request JSON.

    The caller sends this body to POST /api/v1/journal/executions/import using
    the user's EdgeNest bearer token. This helper never handles or stores OAuth
    tokens and never accepts partial history pages.
    """
    account_id = str(expected_ctrader_account_id)
    if not journal_account_id.strip() or expected_ctrader_account_id <= 0:
        raise ValueError("Journal account and authorised cTrader account are required")
    if (
        event.get("event_type") != "journal.execution_history"
        or event.get("provider") != "ctrader"
        or event.get("environment") != "demo"
        or event.get("read_only") is not True
        or str(event.get("account_id")) != account_id
    ):
        raise ValueError("event is not a matching read-only cTrader demo history response")
    payload = event.get("payload")
    if not isinstance(payload, dict) or payload.get("complete") is not True or payload.get("has_more") is True:
        raise ValueError("incomplete cTrader history cannot be imported; request a narrower date range")
    executions = payload.get("executions")
    if not isinstance(executions, list) or not executions:
        raise ValueError("cTrader history contains no importable executions")
    return {
        "journal_account_id": journal_account_id,
        "source_system": "ctrader",
        "executions": executions,
    }
