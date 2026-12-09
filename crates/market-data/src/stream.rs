//! Versioned, read-only streaming market-data contracts shared by providers.
//!
//! Prices are decimal strings on the wire. Chart consumers may parse them to
//! floating point; accounting and risk services must retain decimal precision.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedState {
    Connecting,
    Available,
    Stale,
    Unavailable,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedClassification {
    Demo,
    Live,
    Delayed,
    Synthetic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub provider: String,
    pub environment: String,
    pub state: FeedState,
    pub classification: FeedClassification,
    pub historical_candles: bool,
    pub streaming_quotes: bool,
    pub streaming_candles: bool,
    pub supported_timeframes: Vec<String>,
    pub observed_at_ms: Option<i64>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketQuote {
    pub schema_version: u16,
    pub provider: String,
    pub environment: String,
    pub instrument: String,
    pub provider_symbol: String,
    pub bid: Option<String>,
    pub ask: Option<String>,
    pub timestamp_ms: i64,
    pub received_at_ms: i64,
    pub classification: FeedClassification,
}

impl MarketQuote {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema_version != 1 {
            return Err("unsupported schema version");
        }
        if self.provider.trim().is_empty()
            || self.instrument.trim().is_empty()
            || self.provider_symbol.trim().is_empty()
        {
            return Err("provider and instrument identity are required");
        }
        if self.timestamp_ms <= 0 || self.received_at_ms <= 0 {
            return Err("quote timestamps must be positive");
        }
        if self.bid.is_none() && self.ask.is_none() {
            return Err("quote must contain bid or ask");
        }
        let bid = self
            .bid
            .as_deref()
            .map(|value| value.parse::<rust_decimal::Decimal>())
            .transpose()
            .map_err(|_| "quote prices must be decimal strings")?;
        let ask = self
            .ask
            .as_deref()
            .map(|value| value.parse::<rust_decimal::Decimal>())
            .transpose()
            .map_err(|_| "quote prices must be decimal strings")?;
        if bid.is_some_and(|value| value <= rust_decimal::Decimal::ZERO)
            || ask.is_some_and(|value| value <= rust_decimal::Decimal::ZERO)
        {
            return Err("quote prices must be positive");
        }
        if let (Some(bid), Some(ask)) = (bid, ask) {
            if ask < bid {
                return Err("ask must not be below bid");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote() -> MarketQuote {
        MarketQuote {
            schema_version: 1,
            provider: "ctrader".into(),
            environment: "demo".into(),
            instrument: "EURUSD".into(),
            provider_symbol: "EURUSD".into(),
            bid: Some("1.08000".into()),
            ask: Some("1.08002".into()),
            timestamp_ms: 1_800_000_000_000,
            received_at_ms: 1_800_000_000_010,
            classification: FeedClassification::Demo,
        }
    }

    #[test]
    fn accepts_decimal_string_quote() {
        assert!(quote().validate().is_ok());
    }

    #[test]
    fn rejects_invalid_schema_and_empty_quotes() {
        let mut q = quote();
        q.schema_version = 2;
        assert!(q.validate().is_err());

        let mut q = quote();
        q.bid = None;
        q.ask = None;
        assert!(q.validate().is_err());
    }

    #[test]
    fn rejects_crossed_or_non_positive_quotes() {
        let mut q = quote();
        q.ask = Some("1.07999".into());
        assert!(q.validate().is_err());

        let mut q = quote();
        q.bid = Some("0".into());
        assert!(q.validate().is_err());
    }

    #[test]
    fn serialises_price_as_string_and_classification() {
        let json = serde_json::to_value(quote()).unwrap();
        assert_eq!(json["bid"], "1.08000");
        assert_eq!(json["classification"], "demo");
    }
}
