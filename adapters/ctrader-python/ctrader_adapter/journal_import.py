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


def submit_execution_history(
    client: Any,
    api_base_url: str,
    bearer_token: str,
    journal_account_id: str,
    event: dict[str, Any],
    expected_ctrader_account_id: int,
) -> dict[str, Any]:
    """Persist a complete cTrader history event and reconstruct every position.

    The supplied HTTP client is owned by the host application. The bearer token
    is sent only in Authorization headers and is never returned or logged here.
    Repeating this function is safe: execution source IDs are unique and each
    position reconstruction returns its existing Journal trade on retry.
    """
    if not bearer_token.strip():
        raise ValueError("EdgeNest bearer token is required")
    base = api_base_url.rstrip("/")
    if not base.startswith("https://") and not base.startswith("http://localhost") and not base.startswith("http://127.0.0.1"):
        raise ValueError("EdgeNest API base URL must use HTTPS outside local development")
    body = execution_import_request(
        journal_account_id, event, expected_ctrader_account_id
    )
    headers = {"Authorization": f"Bearer {bearer_token}"}
    imported = client.post(
        f"{base}/api/v1/journal/executions/import",
        headers=headers,
        json=body,
        timeout=30.0,
    )
    imported.raise_for_status()
    import_result = imported.json()

    position_ids = sorted({
        str(row["source_position_id"])
        for row in body["executions"]
        if row.get("source_position_id")
    })
    reconstructed = []
    for position_id in position_ids:
        response = client.post(
            f"{base}/api/v1/journal/executions/reconstruct",
            headers=headers,
            json={
                "journal_account_id": journal_account_id,
                "source_system": "ctrader",
                "source_position_id": position_id,
            },
            timeout=30.0,
        )
        response.raise_for_status()
        reconstructed.append(response.json())

    return {
        "import": import_result,
        "positions_reconstructed": len(reconstructed),
        "positions": reconstructed,
    }
