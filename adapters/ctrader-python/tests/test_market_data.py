from types import SimpleNamespace
import pytest

from ctrader_adapter.market_data import trendbar_to_candle, spot_to_quote
from ctrader_adapter.events import event_envelope
from ctrader_adapter.rate_limit import TokenBucket


def test_trendbar_uses_scaled_relative_ohlc_and_minute_timestamp():
    bar = SimpleNamespace(utcTimestampInMinutes=30_000_000, low=108_000, deltaOpen=20, deltaHigh=80, deltaClose=50)
    candle = trendbar_to_candle(bar, 5)
    assert candle.timestamp_ms == 1_800_000_000_000
    assert candle.low == "1.08000"
    assert candle.open == "1.08020"
    assert candle.high == "1.08080"
    assert candle.close == "1.08050"


def test_invalid_trendbar_is_rejected():
    bar = SimpleNamespace(utcTimestampInMinutes=0, low=108000, deltaOpen=20, deltaHigh=80, deltaClose=50)
    with pytest.raises(ValueError):
        trendbar_to_candle(bar, 5)


def test_quote_keeps_missing_bid_ask_missing():
    class Spot:
        symbolId = 7
        timestamp = 1_800_000_000_000
        bid = 108000
        ask = 108010
        def HasField(self, name): return name == "bid"
    quote = spot_to_quote(Spot(), 5)
    assert quote["bid"] == "1.08000"
    assert "ask" not in quote


def test_event_envelope_is_versioned_and_read_only():
    event = event_envelope("market.quote", 123, "EURUSD", 1_800_000_000_000, {"bid":"1.08"}, event_id="evt")
    assert event["schema_version"] == 1
    assert event["read_only"] is True
    assert event["environment"] == "demo"
    with pytest.raises(ValueError):
        event_envelope("order.created", 123, "EURUSD", 1, {})


def test_token_bucket_enforces_capacity_and_refills():
    now = [0.0]
    bucket = TokenBucket(2, 2, clock=lambda: now[0])
    assert bucket.try_acquire() and bucket.try_acquire()
    assert not bucket.try_acquire()
    now[0] = 0.5
    assert bucket.try_acquire()


def test_quote_rejects_non_positive_price():
    class Spot:
        symbolId = 7
        timestamp = 1_800_000_000_000
        bid = 0
        def HasField(self, name): return name == "bid"
    with pytest.raises(ValueError, match="non-positive"):
        spot_to_quote(Spot(), 5)
