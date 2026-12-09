from types import SimpleNamespace
import pytest
from ctrader_adapter.account import account_snapshot, symbol_metadata


def test_account_snapshot_preserves_decimal_balance_and_source_scale():
    trader = SimpleNamespace(ctidTraderAccountId=123, balance=1234567, moneyDigits=3,
                             depositAssetId=1, balanceVersion=9, accountType=0)
    result = account_snapshot(trader)
    assert result["balance"] == "1234.567"
    assert result["account_id"] == "123"
    assert result["money_digits"] == 3
    assert "equity" not in result


def test_symbol_metadata_requires_valid_identity():
    symbol = SimpleNamespace(symbolId=10, symbolName="EURUSD", digits=5, pipPosition=4)
    assert symbol_metadata(symbol)["name"] == "EURUSD"
    with pytest.raises(ValueError):
        symbol_metadata(SimpleNamespace(symbolId=0, symbolName="", digits=20, pipPosition=0))


def test_account_snapshot_refuses_to_guess_optional_money_precision():
    class Trader:
        ctidTraderAccountId = 123
        balance = 123456
        depositAssetId = 1
        def HasField(self, name): return name != "moneyDigits"
    with pytest.raises(ValueError, match="refusing to guess"):
        account_snapshot(Trader())


def test_demo_account_validation_fails_closed():
    from ctrader_adapter.account import validate_demo_account
    class Account:
        ctidTraderAccountId = 123
        isLive = False
        def HasField(self, name): return True
    validate_demo_account(Account(), 123)
    Account.isLive = True
    with pytest.raises(ValueError, match="live"):
        validate_demo_account(Account(), 123)
    Account.isLive = False
    Account.ctidTraderAccountId = 456
    with pytest.raises(ValueError, match="identity"):
        validate_demo_account(Account(), 123)


def test_demo_account_validation_rejects_unknown_environment():
    from ctrader_adapter.account import validate_demo_account
    class Account:
        ctidTraderAccountId = 123
        isLive = False
        def HasField(self, name): return name != "isLive"
    with pytest.raises(ValueError, match="not explicitly reported"):
        validate_demo_account(Account(), 123)
