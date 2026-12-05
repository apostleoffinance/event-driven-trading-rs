"""Fail-closed configuration for the cTrader read-only proof of concept."""

from __future__ import annotations

import os
from dataclasses import dataclass


class ConfigurationError(ValueError):
    """Connector configuration is missing, invalid, or unsafe."""


@dataclass(frozen=True)
class ConnectorConfig:
    """Non-secret connection settings.

    OAuth tokens and client secrets are deliberately not represented here.
    They will be provided by a dedicated secret/token store integration.
    """

    environment: str
    client_id: str
    redirect_uri: str

    @classmethod
    def from_env(cls) -> "ConnectorConfig":
        environment = os.environ.get("CTRADER_ENV", "").strip().lower()
        if environment != "demo":
            raise ConfigurationError(
                "CTRADER_ENV must be explicitly set to 'demo'; live mode is not supported"
            )

        client_id = os.environ.get("CTRADER_CLIENT_ID", "").strip()
        redirect_uri = os.environ.get("CTRADER_REDIRECT_URI", "").strip()

        if not client_id:
            raise ConfigurationError("CTRADER_CLIENT_ID is required")
        if not redirect_uri:
            raise ConfigurationError("CTRADER_REDIRECT_URI is required")

        return cls(
            environment=environment,
            client_id=client_id,
            redirect_uri=redirect_uri,
        )
