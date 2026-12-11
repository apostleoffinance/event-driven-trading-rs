//! Idempotent user-scoped journal history import endpoint.
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::Row;

use crate::{
    http::{trade_from, TradeWrite},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct ImportRequest {
    pub journal_account_id: String,
    pub source_system: String,
    pub trades: Vec<TradeWrite>,
}

#[derive(Debug, Deserialize)]
pub struct ExecutionImportRequest {
    pub journal_account_id: String,
    pub source_system: String,
    pub executions: Vec<ExecutionWrite>,
}

#[derive(Debug, Deserialize)]
pub struct ReconstructExecutionRequest {
    pub journal_account_id: String,
    pub source_system: String,
    pub source_position_id: String,
}

#[derive(Debug, Deserialize)]
pub struct ExecutionWrite {
    pub source_execution_id: String,
    pub source_position_id: Option<String>,
    pub source_deal_id: Option<String>,
    pub raw_symbol: Option<String>,
    pub execution_type: domain::JournalExecutionType,
    pub side: domain::JournalExecutionSide,
    pub executed_at: DateTime<Utc>,
    pub quantity: Decimal,
    pub price: Decimal,
    #[serde(default)]
    pub commission: Decimal,
    #[serde(default)]
    pub swap: Decimal,
    #[serde(default)]
    pub other_fees: Decimal,
    pub realized_pnl: Option<Decimal>,
    #[serde(default = "default_source_metadata")]
    pub source_metadata: serde_json::Value,
}

fn default_source_metadata() -> serde_json::Value {
    serde_json::json!({})
}

pub async fn import_trades(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ImportRequest>,
) -> Response {
    let claims = match state.auth.authenticate(&headers) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let source_system = input.source_system.trim();
    if source_system.is_empty()
        || source_system.len() > 100
        || input.trades.is_empty()
        || input.trades.len() > 10_000
    {
        return (StatusCode::BAD_REQUEST,Json(serde_json::json!({"error":{"code":"invalid_import","message":"source_system is required and import must contain 1–10000 trades"}}))).into_response();
    }
    let account_exists=sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM journal_accounts WHERE owner_id=$1 AND id=$2 AND archived=FALSE)")
        .bind(&claims.sub).bind(&input.journal_account_id).fetch_one(state.store.pool()).await.unwrap_or(false);
    if !account_exists {
        return (StatusCode::NOT_FOUND,Json(serde_json::json!({"error":{"code":"account_not_found","message":"Journal account not found"}}))).into_response();
    }

    let batch_id = uuid::Uuid::new_v4().to_string();
    let mut tx = match state.store.pool().begin().await {
        Ok(tx) => tx,
        Err(_) => return internal(),
    };
    if sqlx::query("INSERT INTO journal_import_batches(id,owner_id,journal_account_id,source_system,status,source_record_count) VALUES($1,$2,$3,$4,'running',$5)")
        .bind(&batch_id).bind(&claims.sub).bind(&input.journal_account_id).bind(source_system).bind(input.trades.len() as i64)
        .execute(&mut *tx).await.is_err() { return internal(); }

    let mut imported = 0i64;
    let mut skipped = 0i64;
    for write in input.trades {
        let external_id=match write.source_trade_id.as_deref().map(str::trim).filter(|s|!s.is_empty()) {
            Some(id)=>id.to_owned(),
            None=>return (StatusCode::BAD_REQUEST,Json(serde_json::json!({"error":{"code":"source_id_required","message":"Every imported trade must contain source_trade_id for idempotency"}}))).into_response(),
        };
        let mut write = write;
        let checklist_payload = write.checklist.clone();
        let source_payload = write.source_payload.clone();
        let source_position_id = write.source_position_id.clone();
        let source_deal_id = write.source_deal_id.clone();
        let raw_symbol = write.raw_symbol.clone();
        let source_metadata = write.source_metadata.clone();
        write.journal_account_id = input.journal_account_id.clone();
        write.source_system = Some(source_system.to_owned());
        write.source_trade_id = Some(external_id.clone());
        write.source = domain::JournalTradeSource::LegacyImport;
        let trade = trade_from(claims.sub.clone(), uuid::Uuid::new_v4().to_string(), write);
        if let Some(setup_id) = trade.setup_id.as_deref() {
            let owned = sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM journal_setups WHERE owner_id=$1 AND id=$2 AND archived=FALSE)",
            )
            .bind(&claims.sub)
            .bind(setup_id)
            .fetch_one(&mut *tx)
            .await
            .unwrap_or(false);
            if !owned {
                return (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({"error":{"code":"setup_not_found","message":"Journal setup not found"}})),
                )
                    .into_response();
            }
        }
        if let Err(e) = trade.validate() {
            return (StatusCode::BAD_REQUEST,Json(serde_json::json!({"error":{"code":"invalid_trade","message":e.to_string(),"source_trade_id":external_id}}))).into_response();
        }
        let direction = match trade.direction {
            domain::JournalDirection::Long => "long",
            domain::JournalDirection::Short => "short",
        };
        let status = match trade.status {
            domain::JournalTradeStatus::Open => "open",
            domain::JournalTradeStatus::Closed => "closed",
            domain::JournalTradeStatus::Cancelled => "cancelled",
        };
        let inserted=sqlx::query(r#"
            INSERT INTO journal_trades(id,owner_id,journal_account_id,setup_id,symbol,direction,status,source,
              source_system,source_trade_id,opened_at,closed_at,quantity,entry_price,exit_price,stop_loss,take_profit,
              gross_pnl,commission,swap,other_fees,net_pnl,pnl_currency,risk_amount,r_multiple,session,timeframe,timezone,mfe_r,mae_r,notes,tags,setup_valid,rules_followed,emotional_trade,mistake,mistake_notes,discipline_score,acknowledged_warnings,checklist,source_payload,raw_symbol,source_metadata)
            VALUES($1,$2,$3,$4,$5,$6,$7,'legacy_import',$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,$29,$30,$31,$32,$33,$34,$35,$36,$37,$38,$39,$40,$41,$42)
            ON CONFLICT (journal_account_id,source_system,source_trade_id)
              WHERE source_system IS NOT NULL AND source_trade_id IS NOT NULL DO NOTHING
            RETURNING id
        "#)
        .bind(&trade.id).bind(&trade.owner_id).bind(&trade.journal_account_id).bind(&trade.setup_id).bind(&trade.symbol)
        .bind(direction).bind(status).bind(source_system).bind(&external_id).bind(trade.opened_at).bind(trade.closed_at)
        .bind(trade.quantity).bind(trade.entry_price).bind(trade.exit_price).bind(trade.stop_loss).bind(trade.take_profit)
        .bind(trade.gross_pnl).bind(trade.commission).bind(trade.swap).bind(trade.other_fees).bind(trade.net_pnl)
        .bind(&trade.pnl_currency).bind(trade.risk_amount).bind(trade.r_multiple).bind(&trade.session).bind(&trade.timeframe).bind(&trade.timezone).bind(trade.mfe_r).bind(trade.mae_r).bind(&trade.notes).bind(sqlx::types::Json(&trade.tags)).bind(trade.setup_valid).bind(trade.rules_followed).bind(trade.emotional_trade).bind(trade.mistake).bind(&trade.mistake_notes).bind(trade.discipline_score).bind(sqlx::types::Json(&trade.acknowledged_warnings))
        .bind(sqlx::types::Json(&checklist_payload)).bind(sqlx::types::Json(&source_payload))
        .bind(&raw_symbol).bind(sqlx::types::Json(&source_metadata))
        .fetch_optional(&mut *tx).await;
        match inserted {
            Ok(Some(row)) => {
                let trade_id: String = row.get("id");
                let payload =
                    serde_json::to_value(&trade).unwrap_or_else(|_| serde_json::json!({}));
                if sqlx::query("INSERT INTO journal_trade_source_records(id,owner_id,journal_account_id,trade_id,import_batch_id,source_system,source_record_id,source_position_id,source_deal_id,raw_symbol,source_opened_at,source_closed_at,source_payload) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)")
                    .bind(uuid::Uuid::new_v4().to_string()).bind(&claims.sub).bind(&input.journal_account_id).bind(&trade_id)
                    .bind(&batch_id).bind(source_system).bind(&external_id).bind(&source_position_id).bind(&source_deal_id).bind(raw_symbol.as_deref().unwrap_or(&trade.symbol)).bind(trade.opened_at).bind(trade.closed_at).bind(payload)
                    .execute(&mut *tx).await.is_err() { return internal(); }
                imported += 1;
            }
            Ok(None) => skipped += 1,
            Err(_) => return internal(),
        }
    }
    let completed = Utc::now();
    if sqlx::query("UPDATE journal_import_batches SET status='completed',imported_count=$2,skipped_count=$3,failed_count=0,completed_at=$4,reconciliation=$5 WHERE owner_id=$1 AND id=$6")
        .bind(&claims.sub).bind(imported).bind(skipped).bind(completed)
        .bind(serde_json::json!({"source_count":imported+skipped,"inserted":imported,"duplicates":skipped}))
        .bind(&batch_id).execute(&mut *tx).await.is_err() { return internal(); }
    if tx.commit().await.is_err() {
        return internal();
    }
    (StatusCode::CREATED,Json(serde_json::json!({"data":{"batch_id":batch_id,"source_system":source_system,"source_count":imported+skipped,"imported_count":imported,"skipped_count":skipped,"failed_count":0,"status":"completed"}}))).into_response()
}



#[derive(Debug, Deserialize)]
pub struct ReconcileExecutionPositionRequest {
    pub journal_account_id: String,
    pub source_system: String,
    pub source_position_id: String,
    /// Absolute tolerance in the Journal account currency / source units.
    /// Defaults to 1e-8 and is capped at 0.01 to prevent hiding material drift.
    pub tolerance: Option<Decimal>,
}

fn source_decimal(payload: &serde_json::Value, field: &str) -> Option<Decimal> {
    let value = payload.get(field)?;
    if value.is_null() { return None; }
    value.as_str()
        .map(str::to_owned)
        .or_else(|| value.as_number().map(ToString::to_string))
        .and_then(|raw| raw.parse::<Decimal>().ok())
}

fn decimal_text(value: Option<Decimal>) -> serde_json::Value {
    value.map(|v| serde_json::Value::String(v.to_string()))
        .unwrap_or(serde_json::Value::Null)
}

/// Compare an immutable imported source-trade snapshot with the reconstructed
/// Journal trade. Findings are appended to the Journal event ledger; neither
/// source facts nor reconstructed accounting values are modified.
pub async fn reconcile_execution_position(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ReconcileExecutionPositionRequest>,
) -> Response {
    let claims = match state.auth.authenticate(&headers) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let source_system = input.source_system.trim();
    let source_position_id = input.source_position_id.trim();
    if input.journal_account_id.trim().is_empty()
        || source_system.is_empty() || source_system.len() > 100
        || source_position_id.is_empty() || source_position_id.len() > 200
    {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({
            "error":{"code":"invalid_reconciliation_request","message":"journal_account_id, source_system and source_position_id are required"}
        }))).into_response();
    }
    let tolerance = input.tolerance.unwrap_or(Decimal::new(1, 8));
    if tolerance < Decimal::ZERO || tolerance > Decimal::new(1, 2) {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({
            "error":{"code":"invalid_reconciliation_tolerance","message":"tolerance must be between 0 and 0.01"}
        }))).into_response();
    }

    let mut tx = match state.store.pool().begin().await {
        Ok(tx) => tx,
        Err(_) => return internal(),
    };
    let reconstructed = sqlx::query(
        r#"SELECT id, quantity, entry_price, exit_price, gross_pnl, commission,
                  swap, other_fees, net_pnl, pnl_currency
           FROM journal_trades
           WHERE owner_id=$1 AND journal_account_id=$2
             AND source_system=$3 AND source_trade_id=$4
           FOR SHARE"#
    )
    .bind(&claims.sub).bind(&input.journal_account_id)
    .bind(source_system).bind(source_position_id)
    .fetch_optional(&mut *tx).await;
    let reconstructed = match reconstructed {
        Ok(Some(row)) => row,
        Ok(None) => return (StatusCode::NOT_FOUND, Json(serde_json::json!({
            "error":{"code":"reconstructed_trade_not_found","message":"Reconstruct this source position before reconciling it"}
        }))).into_response(),
        Err(_) => return internal(),
    };
    let trade_id: String = match reconstructed.try_get("id") {
        Ok(value) => value,
        Err(_) => return internal(),
    };

    let source_snapshot = sqlx::query_scalar::<_, serde_json::Value>(
        r#"SELECT source_payload
           FROM journal_trade_source_records
           WHERE owner_id=$1 AND journal_account_id=$2 AND source_system=$3
             AND source_position_id=$4 AND trade_id IS DISTINCT FROM $5
           ORDER BY imported_at DESC
           LIMIT 1"#
    )
    .bind(&claims.sub).bind(&input.journal_account_id)
    .bind(source_system).bind(source_position_id).bind(&trade_id)
    .fetch_optional(&mut *tx).await;
    let source_snapshot = match source_snapshot {
        Ok(Some(value)) => value,
        Ok(None) => return (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({
            "error":{"code":"source_snapshot_not_found","message":"No separately imported source-trade snapshot exists for this position; reconciliation cannot be inferred"}
        }))).into_response(),
        Err(_) => return internal(),
    };

    let source_fields = [
        "quantity", "entry_price", "exit_price", "gross_pnl",
        "commission", "swap", "other_fees", "net_pnl"
    ];
    let mut field_results = serde_json::Map::new();
    let mut compared = 0usize;
    let mut discrepancies = Vec::new();
    for field in source_fields {
        let source_value = source_decimal(&source_snapshot, field);
        let reconstructed_value = reconstructed.try_get::<Option<Decimal>, _>(field).ok().flatten();
        let (matches, difference) = match (source_value, reconstructed_value) {
            (Some(source), Some(actual)) => {
                compared += 1;
                let delta = actual - source;
                let matches = delta.abs() <= tolerance;
                if !matches {
                    discrepancies.push(field);
                }
                (Some(matches), Some(delta))
            }
            (None, None) => (None, None),
            _ => {
                discrepancies.push(field);
                (Some(false), None)
            }
        };
        field_results.insert(field.to_owned(), serde_json::json!({
            "source": decimal_text(source_value),
            "reconstructed": decimal_text(reconstructed_value),
            "difference": decimal_text(difference),
            "matches": matches,
            "comparable": source_value.is_some() && reconstructed_value.is_some()
        }));
    }
    if compared == 0 {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({
            "error":{"code":"no_comparable_source_totals","message":"The source snapshot contains no comparable numeric totals"}
        }))).into_response();
    }

    let status = if discrepancies.is_empty() { "matched" } else { "discrepancy" };
    let event_payload = serde_json::json!({
        "source_system": source_system,
        "source_position_id": source_position_id,
        "source_trade_snapshot": source_snapshot,
        "reconstructed_trade_id": trade_id,
        "pnl_currency": reconstructed.try_get::<String, _>("pnl_currency").unwrap_or_default(),
        "tolerance": tolerance.to_string(),
        "status": status,
        "compared_fields": compared,
        "discrepant_fields": discrepancies,
        "fields": field_results,
        "policy": "report_only_no_source_or_reconstructed_values_mutated"
    });
    if sqlx::query(
        "INSERT INTO journal_trade_events(trade_id,owner_id,event_type,actor_id,event_payload) VALUES($1,$2,'execution_reconciliation',$2,$3)"
    )
    .bind(&trade_id).bind(&claims.sub).bind(&event_payload)
    .execute(&mut *tx).await.is_err() {
        return internal();
    }
    if tx.commit().await.is_err() { return internal(); }
    (StatusCode::OK, Json(serde_json::json!({
        "data":{
            "trade_id":trade_id,
            "status":status,
            "compared_fields":compared,
            "discrepant_fields":discrepancies,
            "tolerance":tolerance.to_string(),
            "fields":field_results,
            "source_mutated":false,
            "reconstructed_trade_mutated":false
        }
    }))).into_response()
}


fn internal() -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR,Json(serde_json::json!({"error":{"code":"internal_error","message":"Journal import failed"}}))).into_response()
}


/// Import raw broker executions as unlinked Journal facts. This endpoint does
/// not fabricate a JournalTrade; reconstruction is a separate deterministic step.
pub async fn import_executions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ExecutionImportRequest>,
) -> Response {
    let claims = match state.auth.authenticate(&headers) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let source_system = input.source_system.trim();
    if source_system.is_empty() || source_system.len() > 100
        || input.executions.is_empty() || input.executions.len() > 10_000
    {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({
            "error":{"code":"invalid_execution_import","message":"source_system is required and import must contain 1–10000 executions"}
        }))).into_response();
    }
    let account_exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM journal_accounts WHERE owner_id=$1 AND id=$2 AND archived=FALSE)"
    )
    .bind(&claims.sub).bind(&input.journal_account_id)
    .fetch_one(state.store.pool()).await.unwrap_or(false);
    if !account_exists {
        return (StatusCode::NOT_FOUND, Json(serde_json::json!({
            "error":{"code":"account_not_found","message":"Journal account not found"}
        }))).into_response();
    }

    let batch_id = uuid::Uuid::new_v4().to_string();
    let mut tx = match state.store.pool().begin().await {
        Ok(tx) => tx,
        Err(_) => return internal(),
    };
    if sqlx::query("INSERT INTO journal_import_batches(id,owner_id,journal_account_id,source_system,status,source_record_count) VALUES($1,$2,$3,$4,'running',$5)")
        .bind(&batch_id).bind(&claims.sub).bind(&input.journal_account_id)
        .bind(source_system).bind(input.executions.len() as i64)
        .execute(&mut *tx).await.is_err() {
        return internal();
    }

    // Serialize imports and reconstruction for each source position. Sort
    // lock acquisition to avoid deadlocks when one file contains many positions.
    let mut position_ids = input.executions.iter()
        .filter_map(|execution| execution.source_position_id.clone())
        .collect::<Vec<_>>();
    position_ids.sort();
    position_ids.dedup();
    for position_id in &position_ids {
        let lock_key = format!(
            "journal-execution-position:{}:{}:{}:{}",
            claims.sub, input.journal_account_id, source_system, position_id
        );
        if sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(lock_key)
            .execute(&mut *tx)
            .await
            .is_err()
        {
            return internal();
        }
    }

    let mut imported = 0i64;
    let mut skipped = 0i64;
    for write in input.executions {
        let external_id = write.source_execution_id.trim().to_owned();
        if external_id.is_empty() || external_id.len() > 200 {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({
                "error":{"code":"source_execution_id_required","message":"Every execution requires a source_execution_id"}
            }))).into_response();
        }
        if let Some(position_id) = write.source_position_id.as_deref() {
            let linked_trade_id = sqlx::query_scalar::<_, String>(
                "SELECT id FROM journal_trades WHERE owner_id=$1 AND journal_account_id=$2 AND source_system=$3 AND source_trade_id=$4",
            )
            .bind(&claims.sub)
            .bind(&input.journal_account_id)
            .bind(source_system)
            .bind(position_id)
            .fetch_optional(&mut *tx)
            .await;
            let linked_trade_id = match linked_trade_id {
                Ok(value) => value,
                Err(_) => return internal(),
            };
            if let Some(linked_trade_id) = linked_trade_id {
                let existing = sqlx::query_as::<_, (Option<String>, Option<String>)>(
                    "SELECT trade_id, source_position_id FROM journal_trade_executions WHERE owner_id=$1 AND journal_account_id=$2 AND source_system=$3 AND source_execution_id=$4",
                )
                .bind(&claims.sub)
                .bind(&input.journal_account_id)
                .bind(source_system)
                .bind(&external_id)
                .fetch_optional(&mut *tx)
                .await;
                match existing {
                    Ok(Some((Some(existing_trade_id), Some(existing_position_id))))
                        if existing_trade_id == linked_trade_id && existing_position_id == position_id =>
                    {
                        skipped += 1;
                        continue;
                    }
                    Ok(_) => {
                        return (StatusCode::CONFLICT, Json(serde_json::json!({
                            "error":{"code":"position_already_reconstructed","message":"New executions cannot be appended to a position after it has been reconstructed"}
                        }))).into_response();
                    }
                    Err(_) => return internal(),
                }
            }
        }
        let execution = domain::JournalTradeExecution {
            id: uuid::Uuid::new_v4().to_string(),
            owner_id: claims.sub.clone(),
            journal_account_id: input.journal_account_id.clone(),
            trade_id: None,
            source_system: Some(source_system.to_owned()),
            source_execution_id: Some(external_id.clone()),
            source_position_id: write.source_position_id,
            source_deal_id: write.source_deal_id,
            raw_symbol: write.raw_symbol,
            execution_type: write.execution_type,
            side: write.side,
            executed_at: write.executed_at,
            quantity: write.quantity,
            price: write.price,
            commission: write.commission,
            swap: write.swap,
            other_fees: write.other_fees,
            realized_pnl: write.realized_pnl,
            source_metadata: write.source_metadata,
        };
        if let Err(error) = execution.validate() {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({
                "error":{"code":"invalid_execution","message":error.to_string(),"source_execution_id":external_id}
            }))).into_response();
        }
        let execution_type = match execution.execution_type {
            domain::JournalExecutionType::Entry => "entry",
            domain::JournalExecutionType::Exit => "exit",
        };
        let side = match execution.side {
            domain::JournalExecutionSide::Buy => "buy",
            domain::JournalExecutionSide::Sell => "sell",
        };
        let inserted = sqlx::query(
            r#"INSERT INTO journal_trade_executions(
                id,owner_id,journal_account_id,trade_id,source_system,source_execution_id,
                source_position_id,source_deal_id,raw_symbol,execution_type,side,executed_at,
                quantity,price,commission,swap,other_fees,realized_pnl,metadata,source_metadata
            ) VALUES($1,$2,$3,NULL,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$18)
            ON CONFLICT DO NOTHING"#,
        )
        .bind(&execution.id).bind(&execution.owner_id).bind(&execution.journal_account_id)
        .bind(source_system).bind(&execution.source_execution_id).bind(&execution.source_position_id)
        .bind(&execution.source_deal_id).bind(&execution.raw_symbol).bind(execution_type).bind(side)
        .bind(execution.executed_at).bind(execution.quantity).bind(execution.price)
        .bind(execution.commission).bind(execution.swap).bind(execution.other_fees)
        .bind(execution.realized_pnl).bind(sqlx::types::Json(&execution.source_metadata))
        .execute(&mut *tx).await;
        match inserted {
            Ok(result) if result.rows_affected() == 1 => imported += 1,
            Ok(_) => skipped += 1,
            Err(_) => return internal(),
        }
    }
    if sqlx::query("UPDATE journal_import_batches SET status='completed',imported_count=$2,skipped_count=$3,failed_count=0,completed_at=$4,reconciliation=$5 WHERE owner_id=$1 AND id=$6")
        .bind(&claims.sub).bind(imported).bind(skipped).bind(Utc::now())
        .bind(serde_json::json!({"source_count":imported+skipped,"inserted":imported,"duplicates":skipped,"execution_records":true}))
        .bind(&batch_id).execute(&mut *tx).await.is_err() {
        return internal();
    }
    if tx.commit().await.is_err() {
        return internal();
    }
    (StatusCode::CREATED, Json(serde_json::json!({
        "data":{"batch_id":batch_id,"source_system":source_system,"source_count":imported+skipped,
        "imported_count":imported,"skipped_count":skipped,"failed_count":0,"status":"completed",
        "linked_to_trade":false}
    }))).into_response()
}


/// Reconstruct a staged source position and atomically persist its Journal
/// trade, provenance record and execution links.
pub async fn reconstruct_execution_position(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ReconstructExecutionRequest>,
) -> Response {
    let claims = match state.auth.authenticate(&headers) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let source_system = input.source_system.trim();
    let source_position_id = input.source_position_id.trim();
    if input.journal_account_id.trim().is_empty()
        || source_system.is_empty()
        || source_system.len() > 100
        || source_position_id.is_empty()
        || source_position_id.len() > 200
    {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({
            "error":{"code":"invalid_reconstruction_request","message":"journal_account_id, source_system and source_position_id are required"}
        }))).into_response();
    }

    let proposed_trade_id = uuid::Uuid::new_v4().to_string();
    match state.store.reconstruct_and_persist_journal_position(
        &claims.sub,
        &input.journal_account_id,
        source_system,
        source_position_id,
        &proposed_trade_id,
    ).await {
        Ok(trade_id) => match state.store.get_journal_trade(&claims.sub, &trade_id).await {
            Ok(trade) => (StatusCode::OK, Json(serde_json::json!({
                "data":{"trade":trade,"already_reconstructed":trade_id != proposed_trade_id}
            }))).into_response(),
            Err(_) => internal(),
        },
        Err(persistence::PersistenceError::NotFound(_)) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error":{"code":"source_position_not_found","message":"No staged executions were found for this source position"}})),
        ).into_response(),
        Err(persistence::PersistenceError::Domain(error)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({"error":{"code":"reconstruction_invalid","message":error.to_string()}})),
        ).into_response(),
        Err(persistence::PersistenceError::Other(message)) if message.starts_with("conflict:") => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"error":{"code":"reconstruction_conflict","message":"The source position is already linked inconsistently or has an existing Journal record"}})),
        ).into_response(),
        Err(_) => internal(),
    }
}
