import pytest
from ctrader_adapter.event_transport import RustEventTransport

def test_transport_requires_secure_url_and_token():
 with pytest.raises(ValueError,match="HTTPS"):RustEventTransport("http://example.com","token")
 with pytest.raises(ValueError,match="token"):RustEventTransport("https://market.example.com","")

def test_transport_uses_internal_events_endpoint():
 transport=RustEventTransport("https://market.example.com/","secret")
 assert transport.url=="https://market.example.com/internal/v1/market-data/ctrader/events"
 assert transport.pending==0
