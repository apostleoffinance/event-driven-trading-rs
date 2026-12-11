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
           SET trade_id=$5
           WHERE e.owner_id=$1 AND e.journal_account_id=$2 AND e.source_system=$3
             AND e.source_position_id=$4 AND e.trade_id IS NULL
             AND EXISTS (
               SELECT 1 FROM journal_trades t
               WHERE t.owner_id=$1 AND t.journal_account_id=$2 AND t.id=$5
             )"#,
    )
    .bind(owner_id)
    .bind(journal_account_id)
    .bind(source_system)
    .bind(source_position_id)
    .bind(trade_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}


/// Reconstruct one staged source position and persist its Journal trade and
/// execution links in a single PostgreSQL transaction.
///
/// The source execution rows are locked before reconstruction. A retry after a
/// successful commit returns the already-linked trade; partial linkage is
/// treated as an invariant violation and is never repaired silently.
pub async fn reconstruct_and_persist(
    pool: &PgPool,
    owner_id: &str,
    journal_account_id: &str,
    source_system: &str,
    source_position_id: &str,
    proposed_trade_id: &str,
) -> PersistenceResult<String> {
    if owner_id.trim().is_empty()
        || journal_account_id.trim().is_empty()
        || source_system.trim().is_empty()
        || source_position_id.trim().is_empty()
        || proposed_trade_id.trim().is_empty()
    {
        return Err(PersistenceError::Other(
            "owner, account, source system, source position and trade id are required".into(),
        ));
    }

    let mut tx = pool.begin().await?;
    let lock_key = format!(
        "journal-execution-position:{owner_id}:{journal_account_id}:{source_system}:{source_position_id}"
    );
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(lock_key)
        .execute(&mut *tx)
        .await?;

    let rows = sqlx::query_as::<_, ExecutionRow>(
        r#"SELECT id, owner_id, journal_account_id, trade_id, source_system,
                  source_execution_id, source_position_id, source_deal_id, raw_symbol,
                  execution_type, side, executed_at, quantity, price, commission, swap,
                  other_fees, realized_pnl, source_metadata
           FROM journal_trade_executions
           WHERE owner_id=$1 AND journal_account_id=$2
             AND source_system=$3 AND source_position_id=$4
           ORDER BY executed_at ASC, source_execution_id ASC NULLS LAST, id ASC
           FOR UPDATE"#,
    )
    .bind(owner_id)
    .bind(journal_account_id)
    .bind(source_system)
    .bind(source_position_id)
    .fetch_all(&mut *tx)
    .await?;

    if rows.is_empty() {
        return Err(PersistenceError::NotFound(
            "staged executions for source position".into(),
        ));
    }

    let linked_trade_ids = rows
        .iter()
        .filter_map(|row| row.trade_id.as_deref())
        .collect::<std::collections::HashSet<_>>();
    let linked_count = rows.iter().filter(|row| row.trade_id.is_some()).count();

    if linked_count == rows.len() && linked_trade_ids.len() == 1 {
        let existing_trade_id = (*linked_trade_ids.iter().next().ok_or_else(|| {
            PersistenceError::Other("linked execution set has no trade identity".into())
        })?)
        .to_owned();
        tx.commit().await?;
        return Ok(existing_trade_id);
    }
    if linked_count != 0 {
        return Err(PersistenceError::Other(
            "conflict: source position contains partially or inconsistently linked executions"
                .into(),
        ));
    }

    let executions = rows
        .into_iter()
        .map(JournalTradeExecution::try_from)
        .collect::<PersistenceResult<Vec<_>>>()?;
    let reconstructed = domain::reconstruct_journal_trade(&executions)?;

    let account_currency = sqlx::query_scalar::<_, String>(
        "SELECT currency FROM journal_accounts WHERE owner_id=$1 AND id=$2 AND archived=FALSE FOR SHARE",
    )
    .bind(owner_id)
    .bind(journal_account_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PersistenceError::NotFound("active Journal account".into()))?;

    let direction = match reconstructed.direction {
        JournalExecutionSide::Buy => "long",
        JournalExecutionSide::Sell => "short",
    };
    let status = match reconstructed.status {
        domain::ReconstructedTradeStatus::Open => "open",
        domain::ReconstructedTradeStatus::Closed => "closed",
    };
    let source = if source_system.eq_ignore_ascii_case("mt5") {
        "mt5"
    } else {
        "other"
    };
    let source_deal_ids = executions
        .iter()
        .filter_map(|execution| execution.source_deal_id.clone())
        .collect::<Vec<_>>();
    let execution_ids = executions
        .iter()
        .filter_map(|execution| execution.source_execution_id.clone())
        .collect::<Vec<_>>();
    let source_payload = serde_json::json!({
        "reconstruction": reconstructed,
        "source_execution_ids": execution_ids,
        "source_deal_ids": source_deal_ids,
    });

    // The source position is the stable Journal source-trade identity. The
    // account's own currency is used; no contract multiplier or FX conversion
    // is inferred from execution prices.
    let inserted_trade = sqlx::query_scalar::<_, String>(
        r#"INSERT INTO journal_trades (
              id, owner_id, journal_account_id, symbol, direction, status, source,
              source_system, source_trade_id, source_deal_ids, source_payload,
              opened_at, closed_at, quantity, entry_price, exit_price, gross_pnl,
              commission, swap, other_fees, net_pnl, pnl_currency
           ) VALUES (
              $1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,
              $12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22
           )
           ON CONFLICT (journal_account_id, source_system, source_trade_id)
             WHERE source_system IS NOT NULL AND source_trade_id IS NOT NULL
           DO NOTHING
           RETURNING id"#,
    )
    .bind(proposed_trade_id)
    .bind(owner_id)
    .bind(journal_account_id)
    .bind(&reconstructed.symbol)
    .bind(direction)
    .bind(status)
    .bind(source)
    .bind(source_system)
    .bind(source_position_id)
    .bind(sqlx::types::Json(&source_payload["source_deal_ids"]))
    .bind(sqlx::types::Json(&source_payload))
    .bind(reconstructed.opened_at)
    .bind(reconstructed.closed_at)
    .bind(reconstructed.quantity)
    .bind(reconstructed.entry_price)
    .bind(reconstructed.exit_price)
    .bind(reconstructed.gross_pnl)
    .bind(reconstructed.commission)
    .bind(reconstructed.swap)
    .bind(reconstructed.other_fees)
    .bind(reconstructed.net_pnl)
    .bind(&account_currency)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(persisted_trade_id) = inserted_trade else {
        return Err(PersistenceError::Other(
            "conflict: a Journal trade already exists for this source position".into(),
        ));
    };

    let source_record_id = format!("{persisted_trade_id}:source");
    let source_record_inserted = sqlx::query_scalar::<_, String>(
        r#"INSERT INTO journal_trade_source_records (
              id, owner_id, journal_account_id, trade_id, source_system,
              source_record_id, source_position_id, raw_symbol,
              source_opened_at, source_closed_at, source_payload
           ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
           ON CONFLICT (journal_account_id, source_system, source_record_id)
           DO NOTHING
           RETURNING id"#,
    )
    .bind(&source_record_id)
    .bind(owner_id)
    .bind(journal_account_id)
    .bind(&persisted_trade_id)
    .bind(source_system)
    .bind(source_position_id)
    .bind(source_position_id)
    .bind(&reconstructed.symbol)
    .bind(reconstructed.opened_at)
    .bind(reconstructed.closed_at)
    .bind(sqlx::types::Json(&source_payload))
    .fetch_optional(&mut *tx)
    .await?;

    if source_record_inserted.is_none() {
        let existing_trade_id = sqlx::query_scalar::<_, Option<String>>(
            "SELECT trade_id FROM journal_trade_source_records WHERE journal_account_id=$1 AND source_system=$2 AND source_record_id=$3",
        )
        .bind(journal_account_id)
        .bind(source_system)
        .bind(source_position_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        if existing_trade_id.as_deref() != Some(persisted_trade_id.as_str()) {
            return Err(PersistenceError::Other(
                "conflict: source position provenance belongs to another Journal trade".into(),
            ));
        }
    }

    let linked = sqlx::query(
        r#"UPDATE journal_trade_executions
           SET trade_id=$5
           WHERE owner_id=$1 AND journal_account_id=$2
             AND source_system=$3 AND source_position_id=$4
             AND trade_id IS NULL"#,
    )
    .bind(owner_id)
    .bind(journal_account_id)
    .bind(source_system)
    .bind(source_position_id)
    .bind(&persisted_trade_id)
    .execute(&mut *tx)
    .await?;

    if linked.rows_affected() != executions.len() as u64 {
        return Err(PersistenceError::Other(
            "conflict: execution set changed while reconstruction was being persisted".into(),
        ));
    }

    tx.commit().await?;
    Ok(persisted_trade_id)
}
