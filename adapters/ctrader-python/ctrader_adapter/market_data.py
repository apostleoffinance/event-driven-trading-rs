"""Decimal-safe conversion of cTrader Open API market-data messages."""
from __future__ import annotations
from dataclasses import dataclass
from decimal import Decimal, ROUND_HALF_UP
from typing import Any

PRICE_SCALE = Decimal(100_000)

@dataclass(frozen=True)
class Candle:
    timestamp_ms: int
    open: str
    high: str
    low: str
    close: str
    volume: str | None = None
    def as_dict(self) -> dict[str, Any]:
        result = {"timestamp_ms": self.timestamp_ms, "open": self.open, "high": self.high, "low": self.low, "close": self.close}
        if self.volume is not None: result["volume"] = self.volume
        return result

def _price(value: int, digits: int) -> str:
    if digits < 0 or digits > 12: raise ValueError("symbol digits must be between 0 and 12")
    quantum = Decimal(1).scaleb(-digits)
    return format((Decimal(value) / PRICE_SCALE).quantize(quantum, rounding=ROUND_HALF_UP), "f")

def trendbar_to_candle(bar: Any, digits: int) -> Candle:
    """Decode relative cTrader trendbar values (all prices are 1e-5 scaled)."""
    low = int(bar.low)
    timestamp = int(bar.utcTimestampInMinutes) * 60_000
    candle = Candle(timestamp, _price(low + int(bar.deltaOpen), digits),
                    _price(low + int(bar.deltaHigh), digits), _price(low, digits),
                    _price(low + int(bar.deltaClose), digits))
    values = [Decimal(candle.open), Decimal(candle.high), Decimal(candle.low), Decimal(candle.close)]
    if timestamp <= 0 or min(values) <= 0: raise ValueError("cTrader trendbar contains invalid timestamp or price")
    if values[1] < max(values[0], values[3], values[2]) or values[2] > min(values[0], values[3]):
        raise ValueError("cTrader trendbar OHLC values are inconsistent")
    return candle

def spot_to_quote(event: Any, digits: int) -> dict[str, Any]:
    """Convert ProtoOASpotEvent; absent bid/ask remain absent, never fabricated."""
    result: dict[str, Any] = {"symbol_id": str(int(event.symbolId)), "timestamp_ms": int(getattr(event, "timestamp", 0) or 0)}
    for field in ("bid", "ask"):
        if event.HasField(field): result[field] = _price(int(getattr(event, field)), digits)
    if result["timestamp_ms"] <= 0: raise ValueError("cTrader spot event has no valid timestamp")
    if any(Decimal(result[field]) <= 0 for field in ("bid", "ask") if field in result):
        raise ValueError("cTrader spot event contains a non-positive price")
    if "bid" in result and "ask" in result and Decimal(result["ask"]) < Decimal(result["bid"]):
        raise ValueError("cTrader spot event ask is below bid")
    return result
