from types import SimpleNamespace

import pytest

from ctrader_adapter.history import normalize_deals


class OptionalFields(SimpleNamespace):
    def HasField(self, name):
        return hasattr(self, name)


def test_normalizes_entry_deal_to_journal_execution_contract():
    deal = OptionalFields(
        dealStatus=2, dealId=101, positionId=55, symbolId=7,
        executionTimestamp=1_797_000_000_000, filledVolume=1000,
        executionPrice=1.23456, tradeSide=1, moneyDigits=2, commission=-25,
    )
    rows = normalize_deals([deal], {7: "EURUSD"}, 2)
    assert len(rows) == 1
    row = rows[0]
    assert row["source_metadata"]["provider"] == "ctrader"
    assert row["source_execution_id"] == "101"
    assert row["source_position_id"] == "55"
    assert row["execution_type"] == "entry"
    assert row["side"] == "buy"
    assert row["quantity"] == "10"
    assert row["commission"] == "-0.25"
    assert row["source_metadata"]["source_fee_fields_known"]["commission"] is True


def test_normalizes_close_deal_and_preserves_unknown_conversion_fee():
    close = OptionalFields(
        entryPrice=1.2, grossProfit=1234, swap=-12, commission=-20,
    )
    deal = OptionalFields(
        dealStatus=2, dealId=102, positionId=55, symbolId=7,
        executionTimestamp=1_797_000_060_000, filledVolume=1000,
        executionPrice=1.235, tradeSide=2, moneyDigits=2,
        commission=-20, closePositionDetail=close,
    )
    row = normalize_deals([deal], {7: "EURUSD"}, 2)[0]
    assert row["execution_type"] == "exit"
    assert row["side"] == "sell"
    assert row["realized_pnl"] == "12.34"
    assert row["swap"] == "-0.12"
    assert row["source_metadata"]["source_fee_fields_known"]["other_fees"] is False
    assert row["source_metadata"]["source_fee_fields_known"]["realized_pnl"] is True


def test_rejects_missing_symbol_mapping_and_duplicate_deal_identity():
    deal = OptionalFields(
        dealStatus=2, dealId=101, positionId=55, symbolId=7,
        executionTimestamp=1_797_000_000_000, filledVolume=1000,
        executionPrice=1.23456, tradeSide=1, moneyDigits=2, commission=-25,
    )
    with pytest.raises(ValueError, match="symbol metadata"):
        normalize_deals([deal], {}, 2)
    with pytest.raises(ValueError, match="duplicate deal IDs"):
        normalize_deals([deal, deal], {7: "EURUSD"}, 2)


def test_uses_account_money_precision_when_deal_does_not_supply_money_digits():
    deal = OptionalFields(
        dealStatus=2, dealId=103, positionId=56, symbolId=7,
        executionTimestamp=1_797_000_000_000, filledVolume=100,
        executionPrice=1.2, tradeSide=1, commission=123,
    )
    row = normalize_deals([deal], {7: "EURUSD"}, 3)[0]
    assert row["commission"] == "0.123"
    assert row["source_metadata"]["money_digits"] == 3


def test_ignores_non_filled_deals():
    rejected = OptionalFields(
        dealStatus=4, dealId=101, positionId=55, symbolId=7,
        executionTimestamp=1_797_000_000_000, filledVolume=1000,
        executionPrice=1.23456, tradeSide=1, moneyDigits=2, commission=-25,
    )
    assert normalize_deals([rejected], {7: "EURUSD"}, 2) == []

from ctrader_adapter.journal_import import execution_import_request


def test_journal_bridge_rejects_incomplete_or_wrong_account_history():
    event = {
        "event_type": "journal.execution_history", "provider": "ctrader",
        "environment": "demo", "read_only": True, "account_id": "123",
        "payload": {"complete": False, "has_more": True, "executions": []},
    }
    with pytest.raises(ValueError, match="incomplete"):
        execution_import_request("journal-1", event, 123)
    event["payload"] = {"complete": True, "has_more": False, "executions": [{"source_execution_id": "1"}]}
    with pytest.raises(ValueError, match="matching"):
        execution_import_request("journal-1", {**event, "account_id": "456"}, 123)


def test_journal_bridge_builds_existing_execution_import_contract():
    executions = [{"source_execution_id": "1", "source_position_id": "9"}]
    event = {
        "event_type": "journal.execution_history", "provider": "ctrader",
        "environment": "demo", "read_only": True, "account_id": "123",
        "payload": {"complete": True, "has_more": False, "executions": executions},
    }
    body = execution_import_request("journal-1", event, 123)
    assert body == {
        "journal_account_id": "journal-1",
        "source_system": "ctrader",
        "executions": executions,
    }


def test_submit_history_imports_once_and_reconstructs_each_unique_position():
    from ctrader_adapter.journal_import import submit_execution_history

    class Response:
        def __init__(self, payload): self.payload = payload
        def raise_for_status(self): return None
        def json(self): return self.payload

    class Client:
        def __init__(self): self.calls = []
        def post(self, url, **kwargs):
            self.calls.append((url, kwargs))
            if url.endswith("/import"): return Response({"data": {"batch_id": "batch-1"}})
            return Response({"data": {"trade": {"id": "trade-1"}}})

    rows = [
        {"source_execution_id": "1", "source_position_id": "9"},
        {"source_execution_id": "2", "source_position_id": "9"},
        {"source_execution_id": "3", "source_position_id": "10"},
    ]
    event = {
        "event_type": "journal.execution_history", "provider": "ctrader",
        "environment": "demo", "read_only": True, "account_id": "123",
        "payload": {"complete": True, "has_more": False, "executions": rows},
    }
    client = Client()
    result = submit_execution_history(client, "https://api.example.test", "secret-token", "journal-1", event, 123)
    assert result["positions_reconstructed"] == 2
    assert len(client.calls) == 3
    assert client.calls[0][0].endswith("/api/v1/journal/executions/import")
    assert client.calls[1][1]["json"]["source_position_id"] == "10"
    assert client.calls[2][1]["json"]["source_position_id"] == "9"
    assert all(call[1]["headers"]["Authorization"] == "Bearer secret-token" for call in client.calls)
