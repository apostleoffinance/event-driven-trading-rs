"""Demo-only Spotware SDK session; exposes read-only Open API operations only.

The SDK is imported lazily. Twisted owns its event loop; callbacks receive
normalised, versioned events rather than raw protobuf messages.
"""
from __future__ import annotations

import time
from typing import Callable

from .account import account_snapshot, symbol_metadata, validate_demo_account
from .config import ConnectorConfig, ConfigurationError
from .events import event_envelope
from .market_data import spot_to_quote, trendbar_to_candle


class CTraderSDKUnavailable(RuntimeError):
    pass


class DemoReadOnlySession:
    def __init__(
        self,
        config: ConnectorConfig,
        client_secret: str,
        access_token: str,
        account_id: int,
        on_message: Callable[[object], None] | None = None,
    ):
        if config.environment != "demo":
            raise ConfigurationError("only demo sessions are supported")
        if not client_secret or not access_token or account_id <= 0:
            raise ConfigurationError("client secret, access token and demo account ID are required")
        self.config = config
        self._secret = client_secret
        self._token = access_token
        self.account_id = account_id
        self._on_message = on_message or (lambda _message: None)
        self._client = None
        self._authorized = False
        self._symbols: dict[int, tuple[str, int]] = {}
        self._symbol_names: dict[int, str] = {}
        self._quote_subscriptions: set[int] = set()
        self._bar_subscriptions: set[tuple[int, str]] = set()
        self._limiter = None
        self._money_digits: int | None = None
        self._history_windows: list[tuple[int, int]] = []
        self._history_current_window: tuple[int, int] | None = None
        self._history_deals: dict[int, object] = {}
        self._history_max_rows = 10000

    def start(self) -> None:
        try:
            from ctrader_open_api import Client, EndPoints, TcpProtocol
            from ctrader_open_api.messages.OpenApiMessages_pb2 import (
                ProtoOAApplicationAuthReq,
                ProtoOAGetAccountListByAccessTokenReq,
                ProtoOAAccountAuthReq,
                ProtoOAErrorRes,
                ProtoOAApplicationAuthRes,
                ProtoOAGetAccountListByAccessTokenRes,
                ProtoOAAccountAuthRes,
                ProtoOATraderRes,
                ProtoOASymbolsListRes,
                ProtoOASymbolByIdReq,
                ProtoOASymbolByIdRes,
                ProtoOASpotEvent,
                ProtoOAGetTrendbarsRes,
                ProtoOADealListReq,
                ProtoOADealListRes,
                ProtoOATraderUpdatedEvent,
                ProtoOAAccountDisconnectEvent,
                ProtoOAAccountsTokenInvalidatedEvent,
                ProtoOATraderReq,
                ProtoOASymbolsListReq,
                ProtoOAGetTrendbarsReq,
                ProtoOASubscribeSpotsReq,
                ProtoOASubscribeLiveTrendbarReq,
            )
            from ctrader_open_api.messages.OpenApiModelMessages_pb2 import ProtoOATrendbarPeriod
        except ImportError as exc:
            raise CTraderSDKUnavailable(
                "install the optional ctrader-sdk extra to use the connector"
            ) from exc

        self._messages = {
            name: value for name, value in locals().copy().items()
            if name.startswith("ProtoOA")
        }
        self._messages["ProtoOATrendbarPeriod"] = ProtoOATrendbarPeriod
        self._client = Client(
            EndPoints.PROTOBUF_DEMO_HOST, EndPoints.PROTOBUF_PORT, TcpProtocol
        )

        def connected(client):
            request = ProtoOAApplicationAuthReq()
            request.clientId = self.config.client_id
            request.clientSecret = self._secret
            client.send(request).addErrback(self._failed)

        def received(_client, message):
            from ctrader_open_api import Protobuf

            payload = Protobuf.extract(message)
            payload_type = message.payloadType
            if payload_type == ProtoOAApplicationAuthRes().payloadType:
                request = ProtoOAGetAccountListByAccessTokenReq()
                request.accessToken = self._token
                self._client.send(request).addErrback(self._failed)
            elif payload_type == ProtoOAGetAccountListByAccessTokenRes().payloadType:
                selected = next(
                    (account for account in payload.ctidTraderAccount
                     if int(account.ctidTraderAccountId) == self.account_id),
                    None,
                )
                if selected is None:
                    self.stop()
                    self._on_message({"type": "connector.error", "code": "account_not_authorised"})
                    return
                try:
                    validate_demo_account(selected, self.account_id)
                except ValueError as exc:
                    self.stop()
                    code = "live_account_rejected" if "live" in str(exc) else "account_environment_unverified"
                    self._on_message({"type": "connector.error", "code": code})
                    return
                request = ProtoOAAccountAuthReq()
                request.ctidTraderAccountId = self.account_id
                request.accessToken = self._token
                self._client.send(request).addErrback(self._failed)
            elif payload_type == ProtoOAAccountAuthRes().payloadType:
                if int(payload.ctidTraderAccountId) != self.account_id:
                    self.stop()
                    self._on_message({"type": "connector.error", "code": "account_identity_mismatch"})
                    return
                self._authorized = True
                self._on_message({
                    "type": "account.authorized",
                    "account_id": str(self.account_id),
                    "environment": "demo",
                })
                self._restore_subscriptions()
            elif payload_type == ProtoOAErrorRes().payloadType:
                self._on_message({
                    "type": "connector.error",
                    "code": str(getattr(payload, "errorCode", "unknown")),
                })
            elif payload_type == ProtoOAAccountDisconnectEvent().payloadType:
                if int(payload.ctidTraderAccountId) == self.account_id:
                    self._authorized = False
                    self._on_message({
                        "type": "connector.status",
                        "state": "account_disconnected",
                    })
            elif payload_type == ProtoOAAccountsTokenInvalidatedEvent().payloadType:
                if self.account_id in {int(value) for value in payload.ctidTraderAccountIds}:
                    self._authorized = False
                    self._on_message({
                        "type": "connector.status",
                        "state": "token_invalidated",
                        "action_required": "refresh_token_then_reauthorize",
                    })
            elif payload_type == ProtoOATraderRes().payloadType:
                snapshot = account_snapshot(payload.trader)
                self._money_digits = int(snapshot["money_digits"])
                self._emit_account_snapshot(snapshot)
            elif payload_type == ProtoOATraderUpdatedEvent().payloadType:
                self._emit_account_snapshot(account_snapshot(payload.trader))
            elif payload_type == ProtoOASymbolsListRes().payloadType:
                symbols = []
                for symbol in payload.symbol:
                    symbol_id = int(symbol.symbolId)
                    name = str(symbol.symbolName).strip()
                    self._symbol_names[symbol_id] = name
                    symbols.append({"symbol_id": str(symbol_id), "name": name})
                self._on_message({
                    "type": "instrument.catalog",
                    "provider": "ctrader",
                    "environment": "demo",
                    "account_id": str(self.account_id),
                    "symbols": symbols,
                })
            elif payload_type == ProtoOASymbolByIdRes().payloadType:
                for symbol in payload.symbol:
                    metadata = symbol_metadata(symbol, self._symbol_names.get(int(symbol.symbolId)))
                    symbol_id = int(metadata["symbol_id"])
                    name = self._symbol_names.get(symbol_id, metadata["name"])
                    self.register_symbol(symbol_id, name, metadata["digits"])
                    self._on_message(event_envelope(
                        "instrument.snapshot", self.account_id, name,
                        int(time.time() * 1000), metadata,
                    ))
            elif payload_type == ProtoOASpotEvent().payloadType:
                symbol_id = int(payload.symbolId)
                metadata = self._symbols.get(symbol_id)
                if metadata is None:
                    self._on_message({"type": "connector.warning", "code": "quote_for_unregistered_symbol"})
                    return
                name, digits = metadata
                quote = spot_to_quote(payload, digits)
                quote["instrument"] = name
                if "bid" in quote or "ask" in quote:
                    self._on_message(event_envelope(
                        "market.quote", self.account_id, name,
                        quote["timestamp_ms"], quote,
                    ))
                else:
                    self._on_message({
                        "type": "connector.warning",
                        "code": "spot_event_without_bid_or_ask",
                    })
                # cTrader delivers live trendbars inside ProtoOASpotEvent.trendbar.
                for bar in payload.trendbar:
                    if hasattr(bar, "HasField") and not bar.HasField("period"):
                        self._on_message({
                            "type": "connector.warning",
                            "code": "live_trendbar_missing_period",
                        })
                        continue
                    period = self._messages["ProtoOATrendbarPeriod"].Name(int(bar.period))
                    candle = trendbar_to_candle(bar, digits).as_dict()
                    candle["instrument"] = name
                    candle["timeframe"] = period
                    self._on_message(event_envelope(
                        "market.candle", self.account_id, name,
                        candle["timestamp_ms"], candle,
                    ))
            elif payload_type == ProtoOADealListRes().payloadType:
                self._handle_deal_list_response(payload)
            elif payload_type == ProtoOAGetTrendbarsRes().payloadType:
                symbol_id = int(payload.symbolId)
                metadata = self._symbols.get(symbol_id)
                if metadata is None:
                    self._on_message({"type": "connector.warning", "code": "bars_for_unregistered_symbol"})
                    return
                name, digits = metadata
                for bar in payload.trendbar:
                    candle = trendbar_to_candle(bar, digits).as_dict()
                    candle["instrument"] = name
                    candle["timeframe"] = self._messages["ProtoOATrendbarPeriod"].Name(int(payload.period))
                    self._on_message(event_envelope(
                        "market.candle", self.account_id, name,
                        candle["timestamp_ms"], candle,
                    ))
            else:
                self._on_message({
                    "type": "connector.unhandled_message",
                    "payload_type": int(payload_type),
                })

        self._client.setConnectedCallback(connected)
        self._client.setDisconnectedCallback(
            lambda _client, _reason: self._on_disconnect()
        )
        self._client.setMessageReceivedCallback(received)
        self._client.startService()

    def _on_disconnect(self) -> None:
        self._authorized = False
        self._on_message({"type": "connector.status", "state": "disconnected"})

    def _failed(self, _failure):
        # Do not stringify Twisted failures: they may include request details.
        self._on_message({"type": "connector.error", "code": "transport_failure"})
        return None

    def _send(self, request, *, historical: bool = False) -> None:
        if not self._authorized or self._client is None:
            raise RuntimeError("cTrader demo account is not authenticated")
        if self._limiter is None:
            from .rate_limit import CTraderRateLimiter
            self._limiter = CTraderRateLimiter()
        if not self._limiter.acquire(historical=historical):
            raise RuntimeError("cTrader request rate limit reached; retry later")
        request.ctidTraderAccountId = self.account_id
        self._client.send(request).addErrback(self._failed)

    def _history_error(self, code: str) -> None:
        self._history_windows = []
        self._history_current_window = None
        self._history_deals = {}
        self._on_message({"type": "connector.error", "code": code})

    def _send_next_history_window(self) -> None:
        if not self._history_windows:
            if self._money_digits is None:
                self._history_error("history_money_precision_unavailable")
                return
            try:
                from .history import normalize_deals
                executions = normalize_deals(
                    self._history_deals.values(), self._symbol_names, self._money_digits
                )
            except (TypeError, ValueError):
                self._history_error("history_normalization_failed")
                return
            if len(executions) > 10000:
                self._history_error("history_exceeds_journal_import_limit")
                return
            self._history_current_window = None
            self._history_deals = {}
            self._on_message(event_envelope(
                "journal.execution_history", self.account_id, "ACCOUNT_HISTORY",
                int(time.time() * 1000), {
                    "complete": True, "has_more": False,
                    "returned_deals": len(executions),
                    "normalized_executions": len(executions),
                    "source_system": "ctrader", "executions": executions,
                },
            ))
            return
        start_ms, end_ms = self._history_windows.pop(0)
        self._history_current_window = (start_ms, end_ms)
        request = self._messages["ProtoOADealListReq"]()
        request.fromTimestamp = start_ms
        request.toTimestamp = end_ms
        request.maxRows = self._history_max_rows
        try:
            self._send(request, historical=True)
        except RuntimeError:
            self._history_error("history_request_rate_limited_or_disconnected")

    def _handle_deal_list_response(self, payload) -> None:
        if int(payload.ctidTraderAccountId) != self.account_id:
            self._history_error("history_account_identity_mismatch")
            return
        current = self._history_current_window
        if current is None:
            self._history_error("unexpected_history_response")
            return
        if bool(getattr(payload, "hasMore", False)):
            start_ms, end_ms = current
            if end_ms - start_ms <= 1 or len(self._history_windows) > 4094:
                self._history_error("history_range_cannot_be_partitioned")
                return
            midpoint = (start_ms + end_ms) // 2
            # Re-query both halves; this avoids offset-based paging and ensures
            # no execution is silently dropped when the API reports hasMore.
            self._history_windows = [(start_ms, midpoint), (midpoint + 1, end_ms)] + self._history_windows
        else:
            for deal in payload.deal:
                deal_id = int(getattr(deal, "dealId", 0))
                if deal_id > 0:
                    self._history_deals[deal_id] = deal
        self._history_current_window = None
        self._send_next_history_window()

    def _emit_account_snapshot(self, snapshot: dict) -> None:
        self._on_message(event_envelope(
            "account.snapshot", self.account_id, "ACCOUNT",
            int(time.time() * 1000), snapshot,
        ))

    def _restore_subscriptions(self) -> None:
        """Reapply market subscriptions after the SDK reconnects and re-authenticates."""
        for symbol_id in sorted(self._quote_subscriptions):
            request = self._messages["ProtoOASubscribeSpotsReq"]()
            request.symbolId.append(symbol_id)
            request.subscribeToSpotTimestamp = True
            self._send(request)
        for symbol_id, period in sorted(self._bar_subscriptions):
            request = self._messages["ProtoOASubscribeLiveTrendbarReq"]()
            request.symbolId = symbol_id
            request.period = self._messages["ProtoOATrendbarPeriod"].Value(period)
            self._send(request)

    def request_account_snapshot(self) -> None:
        """Request authenticated account metadata; no equity is inferred."""
        self._send(self._messages["ProtoOATraderReq"]())

    def request_symbols(self, include_archived: bool = False) -> None:
        request = self._messages["ProtoOASymbolsListReq"]()
        request.includeArchivedSymbols = bool(include_archived)
        self._send(request)

    def request_symbol_metadata(self, symbol_id: int) -> None:
        if symbol_id not in self._symbol_names:
            raise ValueError("symbol must first be discovered from the account symbol list")
        request = self._messages["ProtoOASymbolByIdReq"]()
        request.symbolId.append(symbol_id)
        self._send(request)

    def register_symbol(self, symbol_id: int, symbol_name: str, digits: int) -> None:
        if symbol_id <= 0 or not symbol_name.strip() or not 0 <= digits <= 12:
            raise ValueError("invalid cTrader symbol metadata")
        self._symbols[symbol_id] = (symbol_name, digits)

    def request_deal_history(
        self, from_ms: int, to_ms: int, max_rows: int = 10000
    ) -> None:
        """Request a bounded read-only deal-history window for Journal import.

        If the API says more rows exist than maxRows, the response is marked
        incomplete and cannot be treated as import-ready.
        """
        if from_ms <= 0 or to_ms <= from_ms or to_ms > 2_147_483_646_000:
            raise ValueError("cTrader history timestamps must be a valid Unix-millisecond range")
        if not 1 <= max_rows <= 10000:
            raise ValueError("cTrader history max_rows must be between 1 and 10000")
        if not self._authorized:
            raise RuntimeError("cTrader demo account is not authenticated")
        if self._history_current_window is not None or self._history_windows:
            raise RuntimeError("a cTrader history request is already in progress")
        self._history_deals = {}
        self._history_max_rows = max_rows
        self._history_windows = [(from_ms, to_ms)]
        self._send_next_history_window()

    def request_historical_bars(
        self, symbol_id: int, period: str, from_ms: int, to_ms: int
    ) -> None:
        if symbol_id not in self._symbols or from_ms <= 0 or to_ms <= from_ms:
            raise ValueError("symbol must be registered and the historical time range must be valid")
        request = self._messages["ProtoOAGetTrendbarsReq"]()
        request.symbolId = symbol_id
        request.period = self._messages["ProtoOATrendbarPeriod"].Value(period)
        request.fromTimestamp = from_ms
        request.toTimestamp = to_ms
        self._send(request, historical=True)

    def subscribe_quotes(self, symbol_id: int) -> None:
        if symbol_id not in self._symbols:
            raise ValueError("unknown cTrader symbol ID")
        self._quote_subscriptions.add(symbol_id)
        request = self._messages["ProtoOASubscribeSpotsReq"]()
        request.symbolId.append(symbol_id)
        request.subscribeToSpotTimestamp = True
        self._send(request)

    def subscribe_live_bars(self, symbol_id: int, period: str) -> None:
        if symbol_id not in self._symbols:
            raise ValueError("unknown cTrader symbol ID")
        # Spot subscription must be established before live trendbar subscription.
        if symbol_id not in self._quote_subscriptions:
            self.subscribe_quotes(symbol_id)
        self._bar_subscriptions.add((symbol_id, period))
        request = self._messages["ProtoOASubscribeLiveTrendbarReq"]()
        request.symbolId = symbol_id
        request.period = self._messages["ProtoOATrendbarPeriod"].Value(period)
        self._send(request)

    def update_access_token(self, access_token: str) -> None:
        if not access_token.strip():
            raise ValueError("access token is required")
        self._token = access_token

    def reauthorize_account(self) -> None:
        """Re-authorize after a token rotation or server-side account disconnect."""
        if self._client is None:
            raise RuntimeError("cTrader transport is not connected")
        request = self._messages["ProtoOAAccountAuthReq"]()
        request.ctidTraderAccountId = self.account_id
        request.accessToken = self._token
        self._client.send(request).addErrback(self._failed)

    def stop(self) -> None:
        self._authorized = False
        if self._client is not None:
            self._client.stopService()
            self._client = None
