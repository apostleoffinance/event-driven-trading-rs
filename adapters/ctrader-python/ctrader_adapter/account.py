"""Read-only account and symbol normalisation helpers for cTrader responses."""
from __future__ import annotations
from decimal import Decimal
from typing import Any


def _scaled_money(value: int, digits: int) -> str:
    if digits < 0 or digits > 12: raise ValueError("moneyDigits must be between 0 and 12")
    return format(Decimal(int(value)).scaleb(-digits), "f")


def account_snapshot(trader: Any) -> dict[str, Any]:
    """Normalise only fields actually supplied by ProtoOATrader; no inferred equity."""
    account_id = int(trader.ctidTraderAccountId)
    if hasattr(trader, "HasField") and not trader.HasField("moneyDigits"):
        raise ValueError("cTrader account response omitted moneyDigits; refusing to guess balance precision")
    digits = int(getattr(trader, "moneyDigits", 0))
    if account_id <= 0: raise ValueError("invalid cTrader account identity")
    result = {
        "account_id": str(account_id),
        "balance": _scaled_money(trader.balance, digits),
        "deposit_asset_id": str(int(trader.depositAssetId)),
        "money_digits": digits,
    }
    if not hasattr(trader, "HasField") or trader.HasField("balanceVersion"):
        result["balance_version"] = int(trader.balanceVersion)
    if not hasattr(trader, "HasField") or trader.HasField("accountType"):
        result["account_type"] = int(trader.accountType)
    return result


def symbol_metadata(symbol: Any, name: str | None = None) -> dict[str, Any]:
    symbol_id = int(symbol.symbolId)
    digits = int(symbol.digits)
    name = str(name or getattr(symbol, "symbolName", getattr(symbol, "name", ""))).strip()
    if symbol_id <= 0 or not name or not 0 <= digits <= 12:
        raise ValueError("invalid cTrader symbol metadata")
    return {"symbol_id": str(symbol_id), "name": name, "digits": digits,
            "pip_position": int(getattr(symbol, "pipPosition", 0))}


def validate_demo_account(account: Any, expected_account_id: int) -> None:
    """Fail closed unless the OAuth-authorised account is positively identified as demo."""
    if int(account.ctidTraderAccountId) != expected_account_id:
        raise ValueError("cTrader account identity does not match the selected account")
    if hasattr(account, "HasField") and not account.HasField("isLive"):
        raise ValueError("cTrader account environment is not explicitly reported")
    if bool(account.isLive):
        raise ValueError("live cTrader accounts are not supported by this connector")
