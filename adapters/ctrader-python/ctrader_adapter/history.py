"""Read-only cTrader Open API deal-history normalisation for Journal import.

The Open API returns execution timestamps as Unix milliseconds (UTC), deal
volume in hundredths of a unit, and money values scaled by moneyDigits.
Unknown optional fee fields remain explicitly unknown in source metadata.
"""
from __future__ import annotations

from datetime import datetime, timezone
from decimal import Decimal
from typing import Any, Iterable


FILLED = 2
PARTIALLY_FILLED = 3


def _has_field(message: Any, name: str) -> bool:
    has_field = getattr(message, "HasField", None)
    if callable(has_field):
        try:
            return bool(has_field(name))
        except (ValueError, TypeError):
            return False
    return getattr(message, name, None) is not None


def _scaled(value: int, digits: int) -> str:
    if not 0 <= digits <= 12:
        raise ValueError("cTrader moneyDigits must be between 0 and 12")
    return format(Decimal(int(value)).scaleb(-digits), "f")


def normalize_deals(
    deals: Iterable[Any],
    symbol_names: dict[int, str],
    account_money_digits: int,
) -> list[dict[str, Any]]:
    """Convert filled cTrader deals to the existing Journal execution-import contract.

    A closePositionDetail marks an exit. cTrader timestamps are already UTC;
    no broker-local timezone or browser offset is applied.
    """
    result: list[dict[str, Any]] = []
    seen: set[str] = set()
    for deal in deals:
        status = int(getattr(deal, "dealStatus", 0))
        if status not in (FILLED, PARTIALLY_FILLED):
            continue
        deal_id = int(getattr(deal, "dealId", 0))
        position_id = int(getattr(deal, "positionId", 0))
        symbol_id = int(getattr(deal, "symbolId", 0))
        timestamp_ms = int(getattr(deal, "executionTimestamp", 0))
        filled_volume = int(getattr(deal, "filledVolume", 0))
        price = getattr(deal, "executionPrice", None)
        if deal_id <= 0 or position_id <= 0 or timestamp_ms <= 0 or filled_volume <= 0:
            raise ValueError("cTrader deal is missing a stable ID, position, execution time or filled volume")
        if deal_id in seen:
            raise ValueError("cTrader history response contains duplicate deal IDs")
        seen.add(deal_id)
        symbol = str(symbol_names.get(symbol_id, "")).strip()
        if not symbol:
            raise ValueError(f"cTrader symbol metadata is missing for symbol ID {symbol_id}")
        if price is None or Decimal(str(price)) <= 0:
            raise ValueError(f"cTrader deal {deal_id} has no valid execution price")

        digits = (
            int(getattr(deal, "moneyDigits"))
            if _has_field(deal, "moneyDigits")
            else int(account_money_digits)
        )
        close_detail_present = _has_field(deal, "closePositionDetail")
        close_detail = getattr(deal, "closePositionDetail", None) if close_detail_present else None
        is_exit = close_detail_present
        trade_side = int(getattr(deal, "tradeSide", 0))
        if trade_side not in (1, 2):
            raise ValueError(f"cTrader deal {deal_id} has an unknown trade side")

        commission_present = (
            _has_field(close_detail, "commission") if is_exit
            else _has_field(deal, "commission")
        )
        commission_raw = (
            getattr(close_detail, "commission", 0) if is_exit
            else getattr(deal, "commission", 0)
        )
        swap_present = is_exit and _has_field(close_detail, "swap")
        swap_raw = getattr(close_detail, "swap", 0) if is_exit else 0
        conversion_fee_present = is_exit and _has_field(close_detail, "pnlConversionFee")
        conversion_fee_raw = getattr(close_detail, "pnlConversionFee", 0) if is_exit else 0
        realized_present = is_exit and _has_field(close_detail, "grossProfit")
        realized_raw = getattr(close_detail, "grossProfit", 0) if is_exit else 0

        execution = {
            "source_execution_id": str(deal_id),
            "source_position_id": str(position_id),
            "source_deal_id": str(deal_id),
            "raw_symbol": symbol,
            "execution_type": "exit" if is_exit else "entry",
            "side": "buy" if trade_side == 1 else "sell",
            "executed_at": datetime.fromtimestamp(
                timestamp_ms / 1000, tz=timezone.utc
            ).isoformat(),
            "quantity": format(Decimal(filled_volume) / Decimal(100), "f"),
            "price": format(Decimal(str(price)), "f"),
            "commission": _scaled(commission_raw, digits) if commission_present else "0",
            "swap": _scaled(swap_raw, digits) if swap_present else "0",
            "other_fees": _scaled(conversion_fee_raw, digits) if conversion_fee_present else "0",
            "realized_pnl": _scaled(realized_raw, digits) if realized_present else None,
            "source_metadata": {
                "provider": "ctrader",
                "source_protocol": "ctrader_open_api",
                "deal_status": status,
                "money_digits": digits,
                "source_fee_fields_known": {
                    "commission": commission_present,
                    "swap": swap_present,
                    "other_fees": conversion_fee_present,
                    "realized_pnl": realized_present,
                },
                "source_position_id": str(position_id),
                "source_deal_id": str(deal_id),
            },
        }
        result.append(execution)

    result.sort(key=lambda row: (row["executed_at"], row["source_execution_id"]))
    return result
