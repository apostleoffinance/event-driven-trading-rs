"""Demo-only Spotware SDK session; exposes read-only Open API operations only.

This module imports the optional official SDK lazily so pure domain tests do not
need Twisted/protobuf installed. No order-related message classes are imported.
"""
from __future__ import annotations

from typing import Callable

from .config import ConnectorConfig, ConfigurationError


class CTraderSDKUnavailable(RuntimeError):
    pass


class DemoReadOnlySession:
    def __init__(self, config: ConnectorConfig, client_secret: str, access_token: str,
                 account_id: int, on_message: Callable[[object], None] | None = None):
        if config.environment != "demo":
            raise ConfigurationError("only demo sessions are supported")
        if not client_secret or not access_token or account_id <= 0:
            raise ConfigurationError("client secret, access token and demo account ID are required")
        self.config, self._secret, self._token = config, client_secret, access_token
        self.account_id, self._on_message = account_id, on_message or (lambda _message: None)
        self._client = None
        self._reactor = None
        self._authorized = False

    def start(self) -> None:
        try:
            from ctrader_open_api import Client, EndPoints, TcpProtocol
            from ctrader_open_api.messages.OpenApiMessages_pb2 import (
                ProtoOAApplicationAuthReq, ProtoOAGetAccountListByAccessTokenReq,
                ProtoOAAccountAuthReq,
            )
            from twisted.internet import reactor
        except ImportError as exc:
            raise CTraderSDKUnavailable("install the optional ctrader-sdk extra to use the connector") from exc

        self._reactor = reactor
        self._client = Client(EndPoints.PROTOBUF_DEMO_HOST, EndPoints.PROTOBUF_PORT, TcpProtocol)

        def connected(client):
            request = ProtoOAApplicationAuthReq()
            request.clientId = self.config.client_id
            request.clientSecret = self._secret
            client.send(request).addErrback(self._failed)

        def message_received(_client, message):
            from ctrader_open_api import Protobuf
            from ctrader_open_api.messages.OpenApiMessages_pb2 import (
                ProtoOAApplicationAuthRes, ProtoOAGetAccountListByAccessTokenRes,
                ProtoOAAccountAuthRes, ProtoOAErrorRes,
            )
            payload = Protobuf.extract(message)
            if message.payloadType == ProtoOAApplicationAuthRes().payloadType:
                request = ProtoOAGetAccountListByAccessTokenReq()
                request.accessToken = self._token
                self._client.send(request).addErrback(self._failed)
            elif message.payloadType == ProtoOAGetAccountListByAccessTokenRes().payloadType:
                ids = {int(account.ctidTraderAccountId) for account in payload.ctidTraderAccount}
                if self.account_id not in ids:
                    self.stop()
                    raise ConfigurationError("authorised cTrader token does not include selected demo account")
                request = ProtoOAAccountAuthReq()
                request.ctidTraderAccountId = self.account_id
                request.accessToken = self._token
                self._client.send(request).addErrback(self._failed)
            elif message.payloadType == ProtoOAAccountAuthRes().payloadType:
                if int(payload.ctidTraderAccountId) != self.account_id:
                    self.stop()
                    raise ConfigurationError("cTrader authenticated an unexpected account")
                self._authorized = True
                self._on_message({"type": "account.authorized", "account_id": str(self.account_id)})
            elif message.payloadType == ProtoOAErrorRes().payloadType:
                self._on_message({"type": "connector.error", "code": str(getattr(payload, "errorCode", "unknown"))})
            else:
                self._on_message(payload)

        self._client.setConnectedCallback(connected)
        self._client.setDisconnectedCallback(lambda _client, _reason: setattr(self, "_authorized", False))
        self._client.setMessageReceivedCallback(message_received)
        self._client.startService()

    def _failed(self, failure):
        # Never log failure strings: SDK errors may contain request context.
        self._on_message({"type": "connector.error", "code": "transport_failure"})
        return failure

    def send_read_only(self, request) -> None:
        if not self._authorized or self._client is None:
            raise RuntimeError("cTrader demo account is not authenticated")
        # Guard by protobuf class name. This adapter deliberately has no order API.
        allowed = {"ProtoOATraderReq", "ProtoOASymbolsListReq", "ProtoOASymbolByIdReq",
                   "ProtoOAGetTrendbarsReq", "ProtoOASubscribeSpotsReq",
                   "ProtoOASubscribeLiveTrendbarReq", "ProtoOAUnsubscribeSpotsReq",
                   "ProtoOAAssetListReq"}
        if request.__class__.__name__ not in allowed:
            raise ValueError("request is not on the read-only allowlist")
        request.ctidTraderAccountId = self.account_id
        self._client.send(request).addErrback(self._failed)

    def stop(self) -> None:
        self._authorized = False
        if self._client is not None:
            self._client.stopService()
            self._client = None
