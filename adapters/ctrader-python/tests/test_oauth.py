import asyncio
import httpx
import pytest

from ctrader_adapter.oauth import CTraderTokenClient, OAuthError, OAuthState, TokenSet, authorization_url


def test_authorization_url_requests_read_only_scope():
    state = OAuthState.create()
    url = authorization_url("client", "https://edge.test/callback", state)
    assert "scope=accounts" in url
    assert "client_id=client" in url
    assert state.matches(state.state)
    assert not state.matches("wrong")


def test_token_set_requires_rotating_refresh_token():
    token = TokenSet.from_payload({"accessToken":"a", "refreshToken":"r", "expiresIn":3600})
    assert token.access_token == "a" and token.refresh_token == "r"
    with pytest.raises(OAuthError):
        TokenSet.from_payload({"accessToken":"a", "expiresIn":3600})


@pytest.mark.asyncio
async def test_exchange_code_uses_account_auth_scope_and_parses_token():
    def handler(request):
        assert request.url.params["grant_type"] == "authorization_code"
        assert request.url.params["code"] == "one-time-code"
        return httpx.Response(200, json={"accessToken":"access", "refreshToken":"refresh", "expiresIn":3600})
    http = httpx.AsyncClient(transport=httpx.MockTransport(handler))
    client = CTraderTokenClient("id", "secret", "https://edge.test/callback", http)
    token = await client.exchange_code("one-time-code")
    assert token.access_token == "access"
    await http.aclose()


@pytest.mark.asyncio
async def test_oauth_errors_do_not_leak_response_body():
    http = httpx.AsyncClient(transport=httpx.MockTransport(lambda _r: httpx.Response(401, text="SECRET")))
    client = CTraderTokenClient("id", "secret", "https://edge.test/callback", http)
    with pytest.raises(OAuthError) as exc:
        await client.refresh("refresh")
    assert "SECRET" not in str(exc.value)
    await http.aclose()


@pytest.mark.asyncio
async def test_token_manager_rotates_refresh_token_when_near_expiry():
    from ctrader_adapter.oauth import OAuthTokenManager
    class FakeClient:
        calls = 0
        async def refresh(self, token):
            self.calls += 1
            assert token == "refresh-1"
            return TokenSet("access-2", "refresh-2", 7200)
    now = [1000.0]
    client = FakeClient()
    manager = OAuthTokenManager(client, TokenSet("access-1", "refresh-1", 3600),
                                clock=lambda: now[0], refresh_skew_seconds=300)
    assert (await manager.refresh_if_needed()).access_token == "access-1"
    now[0] = 3400.0
    rotated = await manager.refresh_if_needed()
    assert rotated.access_token == "access-2"
    assert rotated.refresh_token == "refresh-2"
    assert client.calls == 1


@pytest.mark.asyncio
async def test_concurrent_forced_refresh_rotates_only_once():
    from ctrader_adapter.oauth import OAuthTokenManager
    class FakeClient:
        calls = 0
        async def refresh(self, token):
            self.calls += 1
            await asyncio.sleep(0)
            return TokenSet("access-next", "refresh-next", 3600)
    client = FakeClient()
    manager = OAuthTokenManager(client, TokenSet("access-old", "refresh-old", 3600))
    first, second = await asyncio.gather(
        manager.refresh_if_needed(force=True),
        manager.refresh_if_needed(force=True),
    )
    assert first.refresh_token == "refresh-next"
    assert second.refresh_token == "refresh-next"
    assert client.calls == 1
