"""Tests for the fail-closed cTrader connector configuration."""

import pytest

from ctrader_adapter.config import ConfigurationError, ConnectorConfig


def test_config_requires_explicit_demo_environment(monkeypatch):
    monkeypatch.delenv("CTRADER_ENV", raising=False)
    monkeypatch.setenv("CTRADER_CLIENT_ID", "demo-client")
    monkeypatch.setenv("CTRADER_REDIRECT_URI", "https://example.invalid/callback")

    with pytest.raises(ConfigurationError, match="explicitly set to 'demo'"):
        ConnectorConfig.from_env()


def test_config_rejects_live_environment(monkeypatch):
    monkeypatch.setenv("CTRADER_ENV", "live")
    monkeypatch.setenv("CTRADER_CLIENT_ID", "demo-client")
    monkeypatch.setenv("CTRADER_REDIRECT_URI", "https://example.invalid/callback")

    with pytest.raises(ConfigurationError, match="live mode is not supported"):
        ConnectorConfig.from_env()


def test_config_requires_client_id(monkeypatch):
    monkeypatch.setenv("CTRADER_ENV", "demo")
    monkeypatch.delenv("CTRADER_CLIENT_ID", raising=False)
    monkeypatch.setenv("CTRADER_REDIRECT_URI", "https://example.invalid/callback")

    with pytest.raises(ConfigurationError, match="CTRADER_CLIENT_ID is required"):
        ConnectorConfig.from_env()


def test_config_requires_redirect_uri(monkeypatch):
    monkeypatch.setenv("CTRADER_ENV", "demo")
    monkeypatch.setenv("CTRADER_CLIENT_ID", "demo-client")
    monkeypatch.delenv("CTRADER_REDIRECT_URI", raising=False)

    with pytest.raises(ConfigurationError, match="CTRADER_REDIRECT_URI is required"):
        ConnectorConfig.from_env()


def test_valid_demo_config(monkeypatch):
    monkeypatch.setenv("CTRADER_ENV", "demo")
    monkeypatch.setenv("CTRADER_CLIENT_ID", "demo-client")
    monkeypatch.setenv("CTRADER_REDIRECT_URI", "https://example.invalid/callback")

    config = ConnectorConfig.from_env()

    assert config.environment == "demo"
    assert config.client_id == "demo-client"
    assert config.redirect_uri == "https://example.invalid/callback"
