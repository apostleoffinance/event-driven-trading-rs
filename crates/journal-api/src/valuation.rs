//! Fail-closed Journal exposure valuation primitives.
//! Price marks and FX rates are supplied by trusted server-side adapters only.
//! Candle history and client-supplied prices are deliberately not accepted.

use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkStatus { Live, Demo, Stale, Missing, Invalid }

#[derive(Debug, Clone)]
pub struct MarkObservation {
    pub price: Option<Decimal>,
    pub currency: String,
    pub source: String,
    pub observed_at: DateTime<Utc>,
    pub status: MarkStatus,
}

#[derive(Debug, Clone)]
pub struct FxObservation {
    /// Units of reporting currency per one unit of source currency.
    pub rate: Decimal,
    pub source: String,
    pub observed_at: DateTime<Utc>,
    pub assumed: bool,
}

/// Implementations must use an authenticated, server-side real-time or
/// explicitly approved valuation feed. Candle history is not a valid source.
pub trait TrustedMarkProvider: Send + Sync {
    fn latest_mark(&self, symbol: &str) -> Option<MarkObservation>;
}

/// FX adapters must return the actual conversion direction requested and
/// must identify assumed rates so they can be rejected for consolidated totals.
pub trait TrustedFxProvider: Send + Sync {
    fn conversion(&self, from: &str, to: &str) -> Option<FxObservation>;
}

/// Explicit no-feed adapters keep the production endpoint fail-closed until
/// a broker/market-data integration is configured for accounting-grade marks.
pub struct NoTrustedMarkProvider;
impl TrustedMarkProvider for NoTrustedMarkProvider {
    fn latest_mark(&self, _symbol: &str) -> Option<MarkObservation> { None }
}
pub struct NoTrustedFxProvider;
impl TrustedFxProvider for NoTrustedFxProvider {
    fn conversion(&self, _from: &str, _to: &str) -> Option<FxObservation> { None }
}

pub fn evaluate_with_providers(
    position: &OpenPosition,
    spec: Option<&InstrumentSpec>,
    marks: &dyn TrustedMarkProvider,
    fx_rates: &dyn TrustedFxProvider,
    reporting_currency: &str,
    now: DateTime<Utc>,
    max_age: Duration,
) -> PositionValuation {
    let mark = marks.latest_mark(&position.symbol);
    let fx = mark.as_ref().and_then(|observation| {
        if observation.currency.eq_ignore_ascii_case(reporting_currency) {
            None
        } else {
            fx_rates.conversion(&observation.currency, reporting_currency)
        }
    });
    evaluate_position(position, spec, mark.as_ref(), fx.as_ref(), reporting_currency, now, max_age)
}

#[derive(Debug, Clone)]
pub struct InstrumentSpec {
    pub symbol: String,
    pub version: i32,
    pub asset_class: String,
    pub quantity_unit: String,
    pub multiplier: Decimal,
    pub base_currency: Option<String>,
    pub quote_currency: String,
}

#[derive(Debug, Clone)]
pub struct OpenPosition {
    pub id: String,
    pub account_id: String,
    pub symbol: String,
    pub direction: String,
    pub quantity: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct PositionValuation {
    pub position_id: String,
    pub account_id: String,
    pub symbol: String,
    pub status: String,
    pub reason: Option<String>,
    pub spec_version: Option<i32>,
    pub asset_class: Option<String>,
    pub quantity_unit: Option<String>,
    pub base_currency: Option<String>,
    pub mark_source: Option<String>,
    pub marked_at: Option<DateTime<Utc>>,
    pub fx_source: Option<String>,
    pub fx_rate_at: Option<DateTime<Utc>>,
    pub quote_currency: Option<String>,
    pub signed_exposure: Option<String>,
    pub gross_exposure: Option<String>,
    pub reporting_currency: String,
    pub reporting_signed_exposure: Option<String>,
    pub reporting_gross_exposure: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExposureReport {
    pub reporting_currency: String,
    pub coverage_complete: bool,
    pub valued_positions: usize,
    pub unvalued_positions: usize,
    pub signed_net_exposure: Option<String>,
    pub gross_exposure: Option<String>,
    pub positions: Vec<PositionValuation>,
}

pub fn evaluate_position(
    position: &OpenPosition,
    spec: Option<&InstrumentSpec>,
    mark: Option<&MarkObservation>,
    fx: Option<&FxObservation>,
    reporting_currency: &str,
    now: DateTime<Utc>,
    max_age: Duration,
) -> PositionValuation {
    let currency = reporting_currency.to_ascii_uppercase();
    let mut result = PositionValuation {
        position_id: position.id.clone(), account_id: position.account_id.clone(), symbol: position.symbol.clone(),
        status: "unvalued".into(), reason: None, spec_version: None, asset_class: None,
        quantity_unit: None, base_currency: None, mark_source: None, marked_at: None, fx_source: None, fx_rate_at: None, quote_currency: None,
        signed_exposure: None, gross_exposure: None,
        reporting_currency: currency.clone(),
        reporting_signed_exposure: None, reporting_gross_exposure: None,
    };
    let Some(spec) = spec else { result.reason = Some("instrument_spec_missing".into()); return result; };
    result.spec_version = Some(spec.version);
    result.asset_class = Some(spec.asset_class.clone());
    result.quantity_unit = Some(spec.quantity_unit.clone());
    result.base_currency = spec.base_currency.clone();
    result.quote_currency = Some(spec.quote_currency.clone());
    if !spec.symbol.eq_ignore_ascii_case(&position.symbol) {
        result.reason = Some("instrument_spec_symbol_mismatch".into()); return result;
    }
    if spec.multiplier <= Decimal::ZERO || position.quantity <= Decimal::ZERO {
        result.reason = Some("invalid_quantity_or_multiplier".into()); return result;
    }
    let Some(mark) = mark else { result.reason = Some("trusted_mark_unavailable".into()); return result; };
    result.mark_source = Some(mark.source.clone());
    result.marked_at = Some(mark.observed_at);
    if !mark.currency.eq_ignore_ascii_case(&spec.quote_currency) {
        result.reason = Some("mark_currency_mismatch".into()); return result;
    }
    if mark.status != MarkStatus::Live {
        result.reason = Some(match mark.status { MarkStatus::Demo => "demo_mark_rejected", MarkStatus::Stale => "stale_mark", MarkStatus::Missing => "mark_missing", MarkStatus::Invalid => "invalid_mark", MarkStatus::Live => "invalid_mark" }.into());
        return result;
    }
    if mark.observed_at > now || now - mark.observed_at > max_age {
        result.reason = Some("stale_or_future_mark".into()); return result;
    }
    let Some(price) = mark.price.filter(|p| *p > Decimal::ZERO) else {
        result.reason = Some("invalid_mark_price".into()); return result;
    };
    let direction = match position.direction.to_ascii_lowercase().as_str() {
        "long" => Decimal::ONE, "short" => -Decimal::ONE,
        _ => { result.reason = Some("invalid_direction".into()); return result; }
    };
    let Some(gross) = position.quantity.checked_mul(price).and_then(|value| value.checked_mul(spec.multiplier)) else {
        result.reason = Some("exposure_overflow".into()); return result;
    };
    let Some(signed) = gross.checked_mul(direction) else {
        result.reason = Some("exposure_overflow".into()); return result;
    };
    result.signed_exposure = Some(signed.to_string());
    result.gross_exposure = Some(gross.to_string());
    if spec.quote_currency.eq_ignore_ascii_case(&currency) {
        result.reporting_signed_exposure = Some(signed.to_string());
        result.reporting_gross_exposure = Some(gross.to_string());
    } else {
        let Some(fx) = fx else { result.reason = Some("fresh_fx_rate_unavailable".into()); return result; };
        if fx.assumed || fx.rate <= Decimal::ZERO || fx.observed_at > now || now - fx.observed_at > max_age {
            result.reason = Some("assumed_stale_or_invalid_fx_rate".into()); return result;
        }
        result.fx_source = Some(fx.source.clone());
        result.fx_rate_at = Some(fx.observed_at);
        let Some(reporting_signed) = signed.checked_mul(fx.rate) else {
            result.reason = Some("fx_conversion_overflow".into()); return result;
        };
        let Some(reporting_gross) = gross.checked_mul(fx.rate) else {
            result.reason = Some("fx_conversion_overflow".into()); return result;
        };
        result.reporting_signed_exposure = Some(reporting_signed.to_string());
        result.reporting_gross_exposure = Some(reporting_gross.to_string());
    }
    result.status = "valued".into();
    result
}

pub fn aggregate(reporting_currency: &str, positions: Vec<PositionValuation>) -> ExposureReport {
    let mut net = Decimal::ZERO;
    let mut gross = Decimal::ZERO;
    let mut valued = 0usize;
    for p in &positions {
        if p.status == "valued" {
            if let (Some(n), Some(g)) = (&p.reporting_signed_exposure, &p.reporting_gross_exposure) {
                if let (Ok(n), Ok(g)) = (n.parse::<Decimal>(), g.parse::<Decimal>()) {
                    net += n; gross += g; valued += 1;
                }
            }
        }
    }
    let unvalued = positions.len().saturating_sub(valued);
    let complete = unvalued == 0;
    ExposureReport {
        reporting_currency: reporting_currency.to_ascii_uppercase(),
        coverage_complete: complete,
        valued_positions: valued,
        unvalued_positions: unvalued,
        // Partial totals are intentionally null: do not misrepresent them as complete.
        signed_net_exposure: complete.then(|| net.to_string()),
        gross_exposure: complete.then(|| gross.to_string()),
        positions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec(currency: &str, multiplier: &str) -> InstrumentSpec {
        InstrumentSpec { symbol:"XAUUSD".into(),version:1,asset_class:"metal".into(),quantity_unit:"lots".into(),multiplier:multiplier.parse().unwrap_or(Decimal::ONE),base_currency:Some("XAU".into()),quote_currency:currency.into() }
    }
    fn position(direction: &str) -> OpenPosition {
        OpenPosition { id:"p1".into(),account_id:"a1".into(),symbol:"XAUUSD".into(),direction:direction.into(),quantity:Decimal::ONE }
    }
    fn mark(now: DateTime<Utc>) -> MarkObservation {
        MarkObservation { price:Some(Decimal::from(2000)),currency:"USD".into(),source:"trusted-test-feed".into(),observed_at:now,status:MarkStatus::Live }
    }
    #[test]
    fn applies_contract_multiplier_and_long_short_sign() {
        let now=Utc::now(); let s=spec("USD","100"); let m=mark(now);
        let long=evaluate_position(&position("long"),Some(&s),Some(&m),None,"USD",now,Duration::seconds(30));
        let short=evaluate_position(&position("short"),Some(&s),Some(&m),None,"USD",now,Duration::seconds(30));
        assert_eq!(long.reporting_signed_exposure.as_deref(),Some("200000"));
        assert_eq!(short.reporting_signed_exposure.as_deref(),Some("-200000"));
        assert_eq!(long.reporting_gross_exposure.as_deref(),Some("200000"));
    }
    #[test]
    fn rejects_demo_and_stale_marks() {
        let now=Utc::now(); let s=spec("USD","1"); let mut m=mark(now); m.status=MarkStatus::Demo;
        assert_eq!(evaluate_position(&position("long"),Some(&s),Some(&m),None,"USD",now,Duration::seconds(5)).reason.as_deref(),Some("demo_mark_rejected"));
        m.status=MarkStatus::Live; m.observed_at=now-Duration::seconds(60);
        assert_eq!(evaluate_position(&position("long"),Some(&s),Some(&m),None,"USD",now,Duration::seconds(5)).reason.as_deref(),Some("stale_or_future_mark"));
    }
    #[test]
    fn rejects_assumed_fx_and_marks_missing_fx_unvalued() {
        let now=Utc::now(); let s=spec("EUR","1"); let mut m=mark(now); m.currency="EUR".into();
        let missing=evaluate_position(&position("long"),Some(&s),Some(&m),None,"USD",now,Duration::seconds(30));
        assert_eq!(missing.reason.as_deref(),Some("fresh_fx_rate_unavailable"));
        let fx=FxObservation { rate:Decimal::ONE,source:"test".into(),observed_at:now,assumed:true };
        let assumed=evaluate_position(&position("long"),Some(&s),Some(&m),Some(&fx),"USD",now,Duration::seconds(30));
        assert_eq!(assumed.reason.as_deref(),Some("assumed_stale_or_invalid_fx_rate"));
    }
    #[test]
    fn requires_valid_mark_and_matching_quote_currency() {
        let now=Utc::now(); let s=spec("USD","1"); let mut m=mark(now);
        m.price=None;
        assert_eq!(evaluate_position(&position("long"),Some(&s),Some(&m),None,"USD",now,Duration::seconds(30)).reason.as_deref(),Some("invalid_mark_price"));
        m.price=Some(Decimal::from(2000)); m.currency="EUR".into();
        assert_eq!(evaluate_position(&position("long"),Some(&s),Some(&m),None,"USD",now,Duration::seconds(30)).reason.as_deref(),Some("mark_currency_mismatch"));
    }

    #[test]
    fn converts_with_fresh_non_assumed_fx_only() {
        let now=Utc::now(); let s=spec("EUR","2"); let mut m=mark(now); m.currency="EUR".into();
        let fx=FxObservation{rate:Decimal::from(2),source:"trusted-fx".into(),observed_at:now,assumed:false};
        let value=evaluate_position(&position("long"),Some(&s),Some(&m),Some(&fx),"USD",now,Duration::seconds(30));
        assert_eq!(value.reporting_signed_exposure.as_deref(),Some("8000"));
        let mut stale=fx.clone(); stale.observed_at=now-Duration::seconds(60);
        assert_eq!(evaluate_position(&position("long"),Some(&s),Some(&m),Some(&stale),"USD",now,Duration::seconds(30)).reason.as_deref(),Some("assumed_stale_or_invalid_fx_rate"));
    }

    #[test]
    fn unsupported_instruments_and_invalid_directions_remain_unvalued() {
        let now=Utc::now(); let s=spec("USD","1"); let m=mark(now);
        assert_eq!(evaluate_position(&position("long"),None,Some(&m),None,"USD",now,Duration::seconds(30)).reason.as_deref(),Some("instrument_spec_missing"));
        let mut p=position("buy");
        assert_eq!(evaluate_position(&p,Some(&s),Some(&m),None,"USD",now,Duration::seconds(30)).reason.as_deref(),Some("invalid_direction"));
        p.direction="long".into();
    }

    #[test]
    fn no_feed_adapter_never_fabricates_a_mark() {
        let now=Utc::now(); let s=spec("USD","1"); let p=position("long");
        let result=evaluate_with_providers(&p,Some(&s),&NoTrustedMarkProvider,&NoTrustedFxProvider,"USD",now,Duration::seconds(30));
        assert_eq!(result.reason.as_deref(),Some("trusted_mark_unavailable"));
        assert_eq!(result.reporting_signed_exposure,None);
    }

    #[test]
    fn complete_portfolio_aggregates_signed_net_and_absolute_gross() {
        let now=Utc::now(); let s=spec("USD","1"); let m=mark(now);
        let long=evaluate_position(&position("long"),Some(&s),Some(&m),None,"USD",now,Duration::seconds(30));
        let mut short_position=position("short"); short_position.id="p2".into(); short_position.quantity=Decimal::from(2);
        let short=evaluate_position(&short_position,Some(&s),Some(&m),None,"USD",now,Duration::seconds(30));
        let report=aggregate("USD",vec![long,short]);
        assert!(report.coverage_complete);
        assert_eq!(report.signed_net_exposure.as_deref(),Some("-2000"));
        assert_eq!(report.gross_exposure.as_deref(),Some("6000"));
    }

    #[test]
    fn partial_coverage_never_emits_portfolio_totals() {
        let now=Utc::now(); let s=spec("USD","1"); let m=mark(now);
        let good=evaluate_position(&position("long"),Some(&s),Some(&m),None,"USD",now,Duration::seconds(30));
        let mut missing=position("short"); missing.id="p2".into();
        let bad=evaluate_position(&missing,None,Some(&m),None,"USD",now,Duration::seconds(30));
        let report=aggregate("USD",vec![good,bad]);
        assert!(!report.coverage_complete);
        assert_eq!(report.signed_net_exposure,None);
        assert_eq!(report.gross_exposure,None);
    }
}
