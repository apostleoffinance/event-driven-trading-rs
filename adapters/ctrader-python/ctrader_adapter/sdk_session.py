"""Demo-only Spotware SDK session; exposes read-only Open API operations only.

The SDK is imported lazily. Twisted owns its event loop; consumers receive
sanitised callbacks and must bridge them to the Rust ingestion boundary.
"""
from __future__ import annotations
from typing import Callable
from .config import ConnectorConfig, ConfigurationError

class CTraderSDKUnavailable(RuntimeError): pass

class DemoReadOnlySession:
    def __init__(self, config: ConnectorConfig, client_secret: str, access_token: str,
                 account_id: int, on_message: Callable[[object], None] | None = None):
        if config.environment != "demo": raise ConfigurationError("only demo sessions are supported")
        if not client_secret or not access_token or account_id <= 0:
            raise ConfigurationError("client secret, access token and demo account ID are required")
        self.config, self._secret, self._token = config, client_secret, access_token
        self.account_id, self._on_message = account_id, on_message or (lambda _message: None)
        self._client = None
        self._authorized = False
        self._symbols: dict[int, tuple[str, int]] = {}

    def start(self) -> None:
        try:
            from ctrader_open_api import Client, EndPoints, TcpProtocol
            from ctrader_open_api.messages.OpenApiMessages_pb2 import (
                ProtoOAApplicationAuthReq, ProtoOAGetAccountListByAccessTokenReq, ProtoOAAccountAuthReq,
                ProtoOATraderReq, ProtoOASymbolsListReq, ProtoOAGetTrendbarsReq,
                ProtoOASubscribeSpotsReq, ProtoOASubscribeLiveTrendbarReq,
            )
            from ctrader_open_api.messages.OpenApiModelMessages_pb2 import ProtoOATrendbarPeriod
        except ImportError as exc:
            raise CTraderSDKUnavailable("install the optional ctrader-sdk extra to use the connector") from exc
        self._messages = {name: value for name, value in locals().copy().items() if name.startswith("ProtoOA")}
        self._client = Client(EndPoints.PROTOBUF_DEMO_HOST, EndPoints.PROTOBUF_PORT, TcpProtocol)
        def connected(client):
            request = ProtoOAApplicationAuthReq(); request.clientId = self.config.client_id; request.clientSecret = self._secret
            client.send(request).addErrback(self._failed)
        def received(_client, message):
            from ctrader_open_api import Protobuf
            from ctrader_open_api.messages.OpenApiMessages_pb2 import (
                ProtoOAApplicationAuthRes, ProtoOAGetAccountListByAccessTokenRes,
                ProtoOAAccountAuthRes, ProtoOAErrorRes,
            )
            payload = Protobuf.extract(message)
            if message.payloadType == ProtoOAApplicationAuthRes().payloadType:
                req = ProtoOAGetAccountListByAccessTokenReq(); req.accessToken = self._token
                self._client.send(req).addErrback(self._failed)
            elif message.payloadType == ProtoOAGetAccountListByAccessTokenRes().payloadType:
                ids = {int(a.ctidTraderAccountId) for a in payload.ctidTraderAccount}
                if self.account_id not in ids:
                    self.stop(); self._on_message({"type":"connector.error", "code":"account_not_authorised"}); return
                req = ProtoOAAccountAuthReq(); req.ctidTraderAccountId = self.account_id; req.accessToken = self._token
                self._client.send(req).addErrback(self._failed)
            elif message.payloadType == ProtoOAAccountAuthRes().payloadType:
                if int(payload.ctidTraderAccountId) != self.account_id:
                    self.stop(); self._on_message({"type":"connector.error", "code":"account_identity_mismatch"}); return
                self._authorized = True
                self._on_message({"type":"account.authorized", "account_id":str(self.account_id), "environment":"demo"})
            elif message.payloadType == ProtoOAErrorRes().payloadType:
                self._on_message({"type":"connector.error", "code":str(getattr(payload,"errorCode","unknown"))})
            else:
                self._on_message(payload)
        self._client.setConnectedCallback(connected)
        self._client.setDisconnectedCallback(lambda _client, _reason: setattr(self, "_authorized", False))
        self._client.setMessageReceivedCallback(received)
        self._client.startService()

    def _failed(self, _failure):
        self._on_message({"type":"connector.error", "code":"transport_failure"})
        return None

    def _send(self, request, *, historical: bool = False) -> None:
        if not self._authorized or self._client is None: raise RuntimeError("cTrader demo account is not authenticated")
        from .rate_limit import CTraderRateLimiter
        if not hasattr(self, "_limiter"): self._limiter = CTraderRateLimiter()
        if not self._limiter.acquire(historical=historical): raise RuntimeError("cTrader request rate limit reached; retry later")
        request.ctidTraderAccountId = self.account_id
        self._client.send(request).addErrback(self._failed)

    def request_account_snapshot(self) -> None:
        """Request the authenticated account's trader metadata; read-only."""
        self._send(self._messages["ProtoOATraderReq"]())

    def request_symbols(self, include_archived: bool = False) -> None:
        request = self._messages["ProtoOASymbolsListReq"](); request.includeArchivedSymbols = bool(include_archived)
        self._send(request)

    def register_symbol(self, symbol_id: int, symbol_name: str, digits: int) -> None:
        if symbol_id <= 0 or not symbol_name.strip() or not 0 <= digits <= 12:
            raise ValueError("invalid cTrader symbol metadata")
        self._symbols[symbol_id] = (symbol_name, digits)

    def request_historical_bars(self, symbol_id: int, period: str, from_ms: int, to_ms: int) -> None:
        if symbol_id not in self._symbols or from_ms <= 0 or to_ms <= from_ms:
            raise ValueError("symbol must be registered and the historical time range must be valid")
        request = self._messages["ProtoOAGetTrendbarsReq"]()
        request.symbolId = symbol_id; request.period = self._messages["ProtoOATrendbarPeriod"].Value(period)
        request.fromTimestamp = from_ms; request.toTimestamp = to_ms
        self._send(request, historical=True)

    def subscribe_quotes(self, symbol_id: int) -> None:
        if symbol_id not in self._symbols: raise ValueError("unknown cTrader symbol ID")
        request = self._messages["ProtoOASubscribeSpotsReq"]()
        request.symbolId.append(symbol_id); request.subscribeToSpotTimestamp = True
        self._send(request)

    def subscribe_live_bars(self, symbol_id: int, period: str) -> None:
        if symbol_id not in self._symbols: raise ValueError("unknown cTrader symbol ID")
        request = self._messages["ProtoOASubscribeLiveTrendbarReq"]()
        request.symbolId = symbol_id; request.period = self._messages["ProtoOATrendbarPeriod"].Value(period)
        self._send(request)

    def stop(self) -> None:
        self._authorized = False
        if self._client is not None: self._client.stopService(); self._client = None
