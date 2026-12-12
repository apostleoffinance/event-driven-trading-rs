//! Imported Journal execution facts.
//!
//! Executions are source facts and may be staged before a JournalTrade exists.
//! They are never OMS fills and cannot authorize order execution.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{money::require_positive, DomainError, DomainResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalExecutionSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalExecutionType {
    Entry,
    Exit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalTradeExecution {
    pub id: String,
    pub owner_id: String,
    pub journal_account_id: String,
    /// None while the source execution is staged and awaiting reconstruction.
    pub trade_id: Option<String>,
    pub source_system: Option<String>,
    pub source_execution_id: Option<String>,
    pub source_position_id: Option<String>,
    pub source_deal_id: Option<String>,
    pub raw_symbol: Option<String>,
    pub execution_type: JournalExecutionType,
    pub side: JournalExecutionSide,
    pub executed_at: DateTime<Utc>,
    pub quantity: Decimal,
    pub price: Decimal,
    pub commission: Decimal,
    pub swap: Decimal,
    pub other_fees: Decimal,
    /// Source-reported realized P&L, when the platform provides it.
    pub realized_pnl: Option<Decimal>,
    pub source_metadata: Value,
}

impl JournalTradeExecution {
    pub fn validate(&self) -> DomainResult<()> {
        for (value, field) in [
            (self.id.as_str(), "execution id"),
            (self.owner_id.as_str(), "owner_id"),
            (self.journal_account_id.as_str(), "journal_account_id"),
        ] {
            if value.trim().is_empty() {
                return Err(DomainError::Validation(format!("{field} must be non-empty")));
            }
        }
        if self.trade_id.as_deref().is_some_and(|v| v.trim().is_empty()) {
            return Err(DomainError::Validation("trade_id cannot be blank".into()));
        }
        if self.source_system.is_some() != self.source_execution_id.is_some() {
            return Err(DomainError::Validation(
                "source_system and source_execution_id must be provided together".into(),
            ));
        }
        if self.source_system.as_deref().is_some_and(|value| value.trim().is_empty())
            || self.source_execution_id.as_deref().is_some_and(|value| value.trim().is_empty())
        {
            return Err(DomainError::Validation(
                "source_system and source_execution_id cannot be blank".into(),
            ));
        }
        if self.source_position_id.as_deref().is_some_and(|value| value.trim().is_empty())
            || self.source_deal_id.as_deref().is_some_and(|value| value.trim().is_empty())
            || self.raw_symbol.as_deref().is_some_and(|value| value.trim().is_empty())
        {
            return Err(DomainError::Validation(
                "source position, deal and symbol identifiers cannot be blank".into(),
            ));
        }
        require_positive(self.quantity, "execution quantity")?;
        require_positive(self.price, "execution price")?;
        if !self.source_metadata.is_object() {
            return Err(DomainError::Validation("source_metadata must be a JSON object".into()));
        }
        Ok(())
    }
}

/// A deterministic reconstruction of one source position/trade lifecycle.
/// P&L is only populated when every closing execution carries source-reported
/// realized P&L; we deliberately do not invent contract multipliers or FX rates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReconstructedJournalTrade {
    pub source_position_id: Option<String>,
    pub symbol: String,
    pub direction: JournalExecutionSide,
    pub status: ReconstructedTradeStatus,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub quantity: Decimal,
    pub remaining_quantity: Decimal,
    pub entry_price: Decimal,
    pub exit_price: Option<Decimal>,
    pub gross_pnl: Option<Decimal>,
    pub commission: Decimal,
    pub swap: Decimal,
    pub other_fees: Decimal,
    pub net_pnl: Option<Decimal>,
    pub execution_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReconstructedTradeStatus {
    Open,
    Closed,
}

#[derive(Debug, Clone)]
struct OpenLot {
    quantity: Decimal,
}

/// Reconstruct a single position from its execution set. Inputs are sorted by
/// (timestamp, source execution ID, local ID) before processing, so file row
/// order and hash-map iteration cannot change the result. A close larger than
/// the remaining position is rejected rather than silently creating a reversal.
pub fn reconstruct_journal_trade(
    executions: &[JournalTradeExecution],
) -> DomainResult<ReconstructedJournalTrade> {
    if executions.is_empty() {
        return Err(DomainError::Validation("at least one execution is required".into()));
    }
    let mut ordered = executions.to_vec();
    ordered.sort_by(|a, b| {
        a.executed_at.cmp(&b.executed_at)
            .then_with(|| a.source_execution_id.cmp(&b.source_execution_id))
            .then_with(|| a.id.cmp(&b.id))
    });
    let first = &ordered[0];
    let symbol = first.raw_symbol.as_deref().filter(|s| !s.trim().is_empty())
        .unwrap_or("UNKNOWN").to_owned();
    let position_id = first.source_position_id.clone();
    let mut direction: Option<JournalExecutionSide> = None;
    let mut lots: Vec<OpenLot> = Vec::new();
    let mut opened_quantity = Decimal::ZERO;
    let mut closed_quantity = Decimal::ZERO;
    let mut entry_notional = Decimal::ZERO;
    let mut exit_notional = Decimal::ZERO;
    let mut commission = Decimal::ZERO;
    let mut swap = Decimal::ZERO;
    let mut other_fees = Decimal::ZERO;
    let mut gross_pnl = Decimal::ZERO;
    let mut all_closes_have_pnl = true;
    let mut all_execution_fees_known = true;
    let mut closed_at = None;
    let mut execution_ids = Vec::with_capacity(ordered.len());

    for execution in &ordered {
        execution.validate()?;
        if execution.owner_id != first.owner_id
            || execution.journal_account_id != first.journal_account_id
            || execution.source_system != first.source_system
            || execution.source_position_id != position_id
            || execution.raw_symbol.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("UNKNOWN") != symbol.as_str()
        {
            return Err(DomainError::Validation(
                "all executions must belong to the same owner, account, source, position and symbol".into(),
            ));
        }
        commission += execution.commission;
        swap += execution.swap;
        other_fees += execution.other_fees;
        // Import adapters store non-null numeric fee columns for compatibility,
        // while source_metadata preserves whether the source actually supplied
        // each fee. Never report net P&L as complete when any source fee is unknown.
        if let Some(known) = execution.source_metadata.get("source_fee_fields_known").and_then(serde_json::Value::as_object) {
            let commission_known = known.get("commission").and_then(serde_json::Value::as_bool).unwrap_or(false);
            let swap_known = known.get("swap").and_then(serde_json::Value::as_bool).unwrap_or(false);
            let other_fees_known = known.get("other_fees").or_else(|| known.get("fee"))
                .and_then(serde_json::Value::as_bool).unwrap_or(false);
            all_execution_fees_known &= commission_known && swap_known && other_fees_known;
        }
        execution_ids.push(execution.source_execution_id.clone().unwrap_or_else(|| execution.id.clone()));

        match execution.execution_type {
            JournalExecutionType::Entry => {
                if direction.is_some_and(|d| d != execution.side) {
                    return Err(DomainError::Validation("entry side changed within a position".into()));
                }
                direction = Some(execution.side);
                opened_quantity += execution.quantity;
                entry_notional += execution.quantity * execution.price;
                lots.push(OpenLot { quantity: execution.quantity });
            }
            JournalExecutionType::Exit => {
                let open_quantity: Decimal = lots.iter().map(|lot| lot.quantity).sum();
                if direction.is_none() || execution.side == direction.unwrap_or(execution.side) {
                    return Err(DomainError::Validation("exit execution must oppose the entry side".into()));
                }
                if execution.quantity > open_quantity {
                    return Err(DomainError::Validation("exit quantity exceeds remaining open quantity".into()));
                }
                let mut remaining = execution.quantity;
                while remaining > Decimal::ZERO {
                    let Some(lot) = lots.first_mut() else {
                        return Err(DomainError::Validation("exit has no matching open entry".into()));
                    };
                    let matched = remaining.min(lot.quantity);
                    lot.quantity -= matched;
                    remaining -= matched;
                    closed_quantity += matched;
                    exit_notional += matched * execution.price;
                    if let Some(pnl) = execution.realized_pnl {
                        // Allocate execution-level realized P&L pro-rata across
                        // the quantity closed by this execution.
                        gross_pnl += pnl * matched / execution.quantity;
                    } else {
                        all_closes_have_pnl = false;
                    }
                    if lot.quantity.is_zero() { lots.remove(0); }
                }
                closed_at = Some(execution.executed_at);
            }
        }
    }

    if opened_quantity.is_zero() {
        return Err(DomainError::Validation("position has no entry executions".into()));
    }
    let remaining_quantity: Decimal = lots.iter().map(|lot| lot.quantity).sum();
    let entry_price = entry_notional / opened_quantity;
    let exit_price = if closed_quantity > Decimal::ZERO {
        Some(exit_notional / closed_quantity)
    } else { None };
    let gross = if closed_quantity > Decimal::ZERO && all_closes_have_pnl {
        Some(gross_pnl)
    } else { None };
    let net = if all_execution_fees_known {
        gross.map(|value| value + commission + swap + other_fees)
    } else {
        None
    };

    Ok(ReconstructedJournalTrade {
        source_position_id: position_id,
        symbol,
        direction: direction.ok_or_else(|| DomainError::Validation("position has no direction".into()))?,
        status: if remaining_quantity.is_zero() { ReconstructedTradeStatus::Closed } else { ReconstructedTradeStatus::Open },
        opened_at: ordered.iter().find(|e| e.execution_type == JournalExecutionType::Entry)
            .map(|e| e.executed_at).ok_or_else(|| DomainError::Validation("position has no entry timestamp".into()))?,
        closed_at: if remaining_quantity.is_zero() { closed_at } else { None },
        quantity: opened_quantity,
        remaining_quantity,
        entry_price,
        exit_price,
        gross_pnl: gross,
        commission,
        swap,
        other_fees,
        net_pnl: net,
        execution_ids,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn execution(id: &str, kind: JournalExecutionType, side: JournalExecutionSide, at: u32, qty: i64, price: i64, pnl: Option<i64>) -> JournalTradeExecution {
        JournalTradeExecution {
            id: id.into(), owner_id: "owner".into(), journal_account_id: "account".into(),
            trade_id: None, source_system: Some("mt5".into()), source_execution_id: Some(id.into()),
            source_position_id: Some("position-1".into()), source_deal_id: Some(id.into()),
            raw_symbol: Some("EURUSD.a".into()), execution_type: kind, side,
            executed_at: Utc.with_ymd_and_hms(2026, 1, 1, 10, at, 0).single().unwrap_or_else(Utc::now),
            quantity: Decimal::from(qty), price: Decimal::new(price, 4),
            commission: Decimal::new(-2, 0), swap: Decimal::ZERO, other_fees: Decimal::ZERO,
            realized_pnl: pnl.map(Decimal::from), source_metadata: json!({"fixture":true}),
        }
    }

    #[test]
    fn refuses_to_mark_net_pnl_complete_when_source_fee_fields_are_unknown() {
        let mut entry = execution("entry", JournalExecutionType::Entry, JournalExecutionSide::Buy, 0, 1, 10000, None);
        entry.source_system = Some("ctrader".into());
        entry.source_metadata = json!({"source_fee_fields_known":{"commission":true,"swap":true,"other_fees":false}});
        let mut exit = execution("exit", JournalExecutionType::Exit, JournalExecutionSide::Sell, 1, 1, 10100, Some(10));
        exit.source_system = Some("ctrader".into());
        exit.source_metadata = json!({"source_fee_fields_known":{"commission":true,"swap":true,"other_fees":false}});
        let result = reconstruct_journal_trade(&[entry, exit]).unwrap();
        assert_eq!(result.gross_pnl, Some(Decimal::from(10)));
        assert_eq!(result.net_pnl, None);
    }

    #[test]
    fn reconstructs_entry_partial_exit_and_final_exit_deterministically() {
        // Deliberately shuffled: the reconstruction must use source timestamps,
        // not caller/file row order.
        let rows = vec![
            execution("x2", JournalExecutionType::Exit, JournalExecutionSide::Sell, 3, 2, 10300, Some(30)),
            execution("e2", JournalExecutionType::Entry, JournalExecutionSide::Buy, 2, 1, 10200, None),
            execution("x1", JournalExecutionType::Exit, JournalExecutionSide::Sell, 1, 1, 10100, Some(10)),
            execution("e1", JournalExecutionType::Entry, JournalExecutionSide::Buy, 0, 2, 10000, None),
        ];
        let result = reconstruct_journal_trade(&rows).unwrap();
        assert_eq!(result.status, ReconstructedTradeStatus::Closed);
        assert_eq!(result.quantity, Decimal::from(3));
        assert_eq!(result.remaining_quantity, Decimal::ZERO);
        assert_eq!(result.entry_price, Decimal::from(2) * Decimal::new(10000, 4) / Decimal::from(3) + Decimal::new(10200, 4) / Decimal::from(3));
        assert_eq!(result.exit_price, Some((Decimal::new(10100, 4) + Decimal::from(2) * Decimal::new(10300, 4)) / Decimal::from(3)));
        assert_eq!(result.gross_pnl, Some(Decimal::from(40)));
        assert_eq!(result.commission, Decimal::from(-8));
        assert_eq!(result.net_pnl, Some(Decimal::from(32)));
    }

    #[test]
    fn leaves_unclosed_remainder_open() {
        let rows = vec![
            execution("e1", JournalExecutionType::Entry, JournalExecutionSide::Buy, 0, 2, 10000, None),
            execution("x1", JournalExecutionType::Exit, JournalExecutionSide::Sell, 1, 1, 10100, Some(10)),
        ];
        let result = reconstruct_journal_trade(&rows).unwrap();
        assert_eq!(result.status, ReconstructedTradeStatus::Open);
        assert_eq!(result.remaining_quantity, Decimal::ONE);
        assert_eq!(result.closed_at, None);
    }

    #[test]
    fn rejects_exit_larger_than_open_quantity() {
        let rows = vec![execution("x1", JournalExecutionType::Exit, JournalExecutionSide::Sell, 0, 1, 10100, Some(1))];
        assert!(reconstruct_journal_trade(&rows).is_err());
    }
}
