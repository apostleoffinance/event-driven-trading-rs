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
