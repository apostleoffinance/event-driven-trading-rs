//! Persistence for imported Journal executions, including unlinked staging rows.
use chrono::{DateTime, Utc};
use domain::{
    JournalExecutionSide, JournalExecutionType, JournalTradeExecution,
};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::{types::Json, FromRow, PgPool};

use crate::error::{PersistenceError, PersistenceResult};

#[derive(Debug, FromRow)]
struct ExecutionRow {
    id: String,
    owner_id: String,
    journal_account_id: String,
    trade_id: Option<String>,
    source_system: Option<String>,
    source_execution_id: Option<String>,
    source_position_id: Option<String>,
    source_deal_id: Option<String>,
    raw_symbol: Option<String>,
    execution_type: String,
    side: String,
    executed_at: DateTime<Utc>,
    quantity: Decimal,
    price: Decimal,
    commission: Decimal,
    swap: Decimal,
    other_fees: Decimal,
    realized_pnl: Option<Decimal>,
    source_metadata: Json<Value>,
}

impl TryFrom<ExecutionRow> for JournalTradeExecution {
    type Error = PersistenceError;

    fn try_from(row: ExecutionRow) -> Result<Self, Self::Error> {
        let execution_type = match row.execution_type.as_str() {
            "entry" => JournalExecutionType::Entry,
            "exit" => JournalExecutionType::Exit,
            other => return Err(PersistenceError::Other(format!("invalid journal execution type: {other}"))),
        };
        let side = match row.side.as_str() {
            "buy" => JournalExecutionSide::Buy,
            "sell" => JournalExecutionSide::Sell,
            other => return Err(PersistenceError::Other(format!("invalid journal execution side: {other}"))),
        };
        Ok(Self {
            id: row.id,
            owner_id: row.owner_id,
            journal_account_id: row.journal_account_id,
            trade_id: row.trade_id,
            source_system: row.source_system,
            source_execution_id: row.source_execution_id,
            source_position_id: row.source_position_id,
            source_deal_id: row.source_deal_id,
            raw_symbol: row.raw_symbol,
            execution_type,
            side,
            executed_at: row.executed_at,
            quantity: row.quantity,
            price: row.price,
            commission: row.commission,
            swap: row.swap,
            other_fees: row.other_fees,
            realized_pnl: row.realized_pnl,
            source_metadata: row.source_metadata.0,
        })
    }
}

fn execution_type(value: JournalExecutionType) -> &'static str {
    match value { JournalExecutionType::Entry => "entry", JournalExecutionType::Exit => "exit" }
}
fn side(value: JournalExecutionSide) -> &'static str {
    match value { JournalExecutionSide::Buy => "buy", JournalExecutionSide::Sell => "sell" }
}

/// Insert a normalized execution. A repeated platform execution identity is a
/// successful no-op, making retries safe even when no Journal trade exists yet.
pub async fn insert(pool: &PgPool, execution: &JournalTradeExecution) -> PersistenceResult<bool> {
    execution.validate()?;
    let result = sqlx::query(
        r#"INSERT INTO journal_trade_executions (
            id, owner_id, journal_account_id, trade_id, source_system, source_execution_id,
            source_position_id, source_deal_id, raw_symbol, execution_type, side, executed_at,
            quantity, price, commission, swap, other_fees, realized_pnl, metadata, source_metadata
        ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$19)
        ON CONFLICT DO NOTHING"#,
    )
    .bind(&execution.id)
    .bind(&execution.owner_id)
    .bind(&execution.journal_account_id)
    .bind(&execution.trade_id)
    .bind(&execution.source_system)
    .bind(&execution.source_execution_id)
    .bind(&execution.source_position_id)
    .bind(&execution.source_deal_id)
    .bind(&execution.raw_symbol)
    .bind(execution_type(execution.execution_type))
    .bind(side(execution.side))
    .bind(execution.executed_at)
    .bind(execution.quantity)
    .bind(execution.price)
    .bind(execution.commission)
    .bind(execution.swap)
    .bind(execution.other_fees)
    .bind(execution.realized_pnl)
    .bind(Json(&execution.source_metadata))
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn list_unlinked(
    pool: &PgPool,
    owner_id: &str,
    journal_account_id: &str,
    source_system: Option<&str>,
    source_position_id: Option<&str>,
) -> PersistenceResult<Vec<JournalTradeExecution>> {
    if owner_id.trim().is_empty() || journal_account_id.trim().is_empty() {
        return Err(PersistenceError::Other("owner and journal account are required".into()));
    }
    let rows = sqlx::query_as::<_, ExecutionRow>(
        r#"SELECT id, owner_id, journal_account_id, trade_id, source_system,
            source_execution_id, source_position_id, source_deal_id, raw_symbol,
            execution_type, side, executed_at, quantity, price, commission, swap,
            other_fees, realized_pnl, source_metadata
          FROM journal_trade_executions
          WHERE owner_id=$1 AND journal_account_id=$2 AND trade_id IS NULL
            AND ($3::TEXT IS NULL OR source_system=$3)
            AND ($4::TEXT IS NULL OR source_position_id=$4)
          ORDER BY executed_at ASC, source_execution_id ASC NULLS LAST, id ASC"#,
    )
    .bind(owner_id)
    .bind(journal_account_id)
    .bind(source_system)
    .bind(source_position_id)
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(JournalTradeExecution::try_from).collect()
}

/// Link only the exact staged source position to a reconstructed Journal trade.
/// Existing links are never overwritten.
pub async fn link_position(
    pool: &PgPool,
    owner_id: &str,
    journal_account_id: &str,
    source_system: &str,
    source_position_id: &str,
    trade_id: &str,
) -> PersistenceResult<u64> {
    let result = sqlx::query(
        r#"UPDATE journal_trade_executions e
           SET trade_id=$6
           WHERE e.owner_id=$1 AND e.journal_account_id=$2 AND e.source_system=$3
             AND e.source_position_id=$4 AND e.trade_id IS NULL
             AND EXISTS (
               SELECT 1 FROM journal_trades t
               WHERE t.owner_id=$1 AND t.journal_account_id=$2 AND t.id=$6
             )"#,
    )
    .bind(owner_id)
    .bind(journal_account_id)
    .bind(source_system)
    .bind(source_position_id)
    .bind(trade_id)
    .bind(trade_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
