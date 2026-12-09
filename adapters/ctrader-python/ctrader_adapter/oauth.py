"""cTrader OAuth helpers. Tokens are returned to the caller and never persisted here."""
from __future__ import annotations

from dataclasses import dataclass
import asyncio
from urllib.parse import urlencode
import secrets

import httpx

AUTH_URL = "https://id.ctrader.com/my/settings/openapi/grantingaccess/"
TOKEN_URL = "https://openapi.ctrader.com/apps/token"


class OAuthError(RuntimeError):
    """OAuth exchange failed; messages intentionally exclude secrets and response bodies."""


@dataclass(frozen=True)
class OAuthState:
    state: str

    @classmethod
    def create(cls) -> "OAuthState":
        return cls(state=secrets.token_urlsafe(32))

    def matches(self, supplied: str) -> bool:
        return secrets.compare_digest(self.state, supplied)


@dataclass(frozen=True)
class TokenSet:
    access_token: str
    refresh_token: str
    expires_in: int
    token_type: str = "Bearer"

    @classmethod
    def from_payload(cls, payload: dict) -> "TokenSet":
        try:
            access = payload["accessToken"]
            refresh = payload["refreshToken"]
            if not isinstance(access, str) or not isinstance(refresh, str):
                raise TypeError("token values must be strings")
            access = access.strip()
            refresh = refresh.strip()
            expires = int(payload["expiresIn"])
            token_type = str(payload.get("tokenType", "Bearer"))
        except (KeyError, TypeError, ValueError) as exc:
            raise OAuthError("cTrader returned an invalid token response") from exc
        if not access or not refresh or expires <= 0:
            raise OAuthError("cTrader returned an incomplete token response")
        return cls(access, refresh, expires, token_type)


def authorization_url(client_id: str, redirect_uri: str, state: OAuthState) -> str:
    if not client_id.strip() or not redirect_uri.strip():
        raise OAuthError("client ID and redirect URI are required")
    query = urlencode({
        "client_id": client_id,
        "redirect_uri": redirect_uri,
        "scope": "accounts",
        "product": "web",
        "state": state.state,
    })
    return f"{AUTH_URL}?{query}"


class CTraderTokenClient:
    """Small async HTTP client for code exchange and refresh token rotation."""

    def __init__(self, client_id: str, client_secret: str, redirect_uri: str,
                 http_client: httpx.AsyncClient | None = None):
        if not client_id.strip() or not client_secret.strip() or not redirect_uri.strip():
            raise OAuthError("cTrader OAuth configuration is incomplete")
        self._client_id = client_id
        self._client_secret = client_secret
        self._redirect_uri = redirect_uri
        self._http = http_client or httpx.AsyncClient(timeout=httpx.Timeout(10.0))
        self._owns_client = http_client is None

    async def exchange_code(self, code: str) -> TokenSet:
        if not code.strip():
            raise OAuthError("authorization code is required")
        return await self._request({
            "grant_type": "authorization_code", "code": code,
            "redirect_uri": self._redirect_uri,
        })

    async def refresh(self, refresh_token: str) -> TokenSet:
        if not refresh_token.strip():
            raise OAuthError("refresh token is required")
        return await self._request({"grant_type": "refresh_token", "refresh_token": refresh_token})

    async def _request(self, params: dict[str, str]) -> TokenSet:
        params.update({"client_id": self._client_id, "client_secret": self._client_secret})
        try:
            response = await self._http.get(TOKEN_URL, params=params, headers={"Accept": "application/json"})
            response.raise_for_status()
            payload = response.json()
            if not isinstance(payload, dict) or payload.get("errorCode"):
                raise OAuthError("cTrader rejected the OAuth request")
            return TokenSet.from_payload(payload)
        except OAuthError:
            raise
        except (httpx.HTTPError, ValueError) as exc:
            raise OAuthError("cTrader OAuth request failed") from None

    async def aclose(self) -> None:
        if self._owns_client:
            await self._http.aclose()


class OAuthTokenManager:
    """In-memory token lifecycle coordinator; inject a secure store at the host boundary.

    The manager never writes tokens to disk or logs them. The caller is responsible
    for storing the current TokenSet in an encrypted secret store between processes.
    """
    def __init__(self, token_client: CTraderTokenClient, tokens: TokenSet, clock=None,
                 refresh_skew_seconds: int = 300):
        import time
        self._client = token_client
        self._tokens = tokens
        self._clock = clock or time.time
        self._refresh_skew = max(30, int(refresh_skew_seconds))
        self._lock = asyncio.Lock()
        self._expires_at = self._clock() + tokens.expires_in

    @property
    def access_token(self) -> str:
        return self._tokens.access_token

    @property
    def current_tokens(self) -> TokenSet:
        return self._tokens

    async def refresh_if_needed(self, force: bool = False) -> TokenSet:
        observed_refresh_token = self._tokens.refresh_token
        async with self._lock:
            # Concurrent forced callers share the first caller's rotation.
            if force and self._tokens.refresh_token != observed_refresh_token:
                return self._tokens
            if force or self._clock() >= self._expires_at - self._refresh_skew:
                rotated = await self._client.refresh(self._tokens.refresh_token)
                self._tokens = rotated
                self._expires_at = self._clock() + rotated.expires_in
            return self._tokens
