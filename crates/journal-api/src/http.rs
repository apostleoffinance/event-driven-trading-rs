use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use domain::{JournalDirection, JournalTrade, JournalTradeSource, JournalTradeStatus};
use persistence::repos::JournalTradeListQuery;
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::PgPool;

use crate::{
    auth::{ApiAuthError, Claims},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub journal_account_id: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub closed_from: Option<DateTime<Utc>>,
    pub closed_to: Option<DateTime<Utc>>,
    pub symbol: Option<String>,
    pub setup_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TradeWrite {
    pub journal_account_id: String,
    pub setup_id: Option<String>,
    pub symbol: String,
    pub direction: JournalDirection,
    pub status: JournalTradeStatus,
    #[serde(default = "default_source")]
    pub source: JournalTradeSource,
    pub source_system: Option<String>,
    pub source_trade_id: Option<String>,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub quantity: Decimal,
    pub entry_price: Decimal,
    pub exit_price: Option<Decimal>,
    pub stop_loss: Option<Decimal>,
    pub take_profit: Option<Decimal>,
    pub gross_pnl: Option<Decimal>,
    #[serde(default)]
    pub commission: Decimal,
    #[serde(default)]
    pub swap: Decimal,
    #[serde(default)]
    pub other_fees: Decimal,
    pub net_pnl: Option<Decimal>,
    #[serde(default = "default_currency")]
    pub pnl_currency: String,
    pub risk_amount: Option<Decimal>,
    pub r_multiple: Option<Decimal>,
    pub session: Option<String>,
    pub timeframe: Option<String>,
    pub timezone: Option<String>,
    pub mfe_r: Option<Decimal>,
    pub mae_r: Option<Decimal>,
    pub notes: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub setup_valid: Option<bool>,
    pub rules_followed: Option<bool>,
    pub emotional_trade: Option<bool>,
    pub mistake: Option<bool>,
    pub mistake_notes: Option<String>,
    pub discipline_score: Option<i16>,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
    #[serde(default = "default_json_object")]
    pub checklist: serde_json::Value,
    #[serde(default = "default_json_object")]
    pub source_payload: serde_json::Value,
    #[serde(default)]
    pub source_position_id: Option<String>,
    #[serde(default)]
    pub source_deal_id: Option<String>,
    #[serde(default)]
    pub raw_symbol: Option<String>,
    #[serde(default = "default_json_object")]
    pub source_metadata: serde_json::Value,
}
fn default_source() -> JournalTradeSource {
    JournalTradeSource::Manual
}
fn default_currency() -> String {
    "USD".into()
}
fn default_json_object() -> serde_json::Value {
    serde_json::json!({})
}

fn owner(state: &AppState, headers: &HeaderMap) -> Result<Claims, ApiAuthError> {
    state.auth.authenticate(headers)
}

#[derive(Debug, sqlx::FromRow)]
struct EffectiveSessionRow {
    id: String,
    session_override: Option<String>,
    effective_session: String,
}

async fn with_effective_sessions(
    pool: &PgPool,
    owner_id: &str,
    trades: Vec<JournalTrade>,
) -> Result<Vec<serde_json::Value>, sqlx::Error> {
    if trades.is_empty() {
        return Ok(Vec::new());
    }
    let ids = trades.iter().map(|trade| trade.id.clone()).collect::<Vec<_>>();
    let rows = sqlx::query_as::<_, EffectiveSessionRow>(
        r#"
        SELECT t.id, journal_normalize_session_override(t.session) AS session_override,
          COALESCE(
            journal_normalize_session_override(t.session),
            journal_classify_session(t.opened_at, COALESCE(pref.session_windows,
              '{"asia":{"timezone":"Asia/Tokyo","start":"09:00","end":"18:00"},"london":{"timezone":"Europe/London","start":"08:00","end":"17:00"},"new_york":{"timezone":"America/New_York","start":"08:00","end":"17:00"}}'::jsonb))
          ) AS effective_session
        FROM journal_trades t
        LEFT JOIN journal_session_preferences pref ON pref.owner_id=t.owner_id
        WHERE t.owner_id=$1 AND t.id=ANY($2)
        "#,
    )
    .bind(owner_id)
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    let sessions = rows
        .into_iter()
        .map(|row| (row.id, (row.session_override, row.effective_session)))
        .collect::<std::collections::HashMap<_, _>>();

    trades
        .into_iter()
        .map(|trade| {
            let (override_value, effective_value) = sessions
                .get(&trade.id)
                .cloned()
                .unwrap_or((None, "Unclassified".to_owned()));
            let mut value = serde_json::to_value(trade)
                .map_err(|error| sqlx::Error::Protocol(error.to_string()))?;
            value["session_override"] = serde_json::json!(override_value);
            value["session"] = serde_json::json!(effective_value);
            Ok(value)
        })
        .collect()
}

fn is_session_placeholder(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(),
        "" | "unspecified" | "unclassified" | "not classified" | "unknown" | "n/a" | "na" | "none" | "null" | "-")
}

#[cfg(test)]
mod session_override_tests {
    use super::is_session_placeholder;

    #[test]
    fn placeholder_session_values_are_not_manual_overrides() {
        for value in ["", "  ", "Unspecified", "UNCLASSIFIED", "Not classified", "Unknown", "N/A", "none", "-"] {
            assert!(is_session_placeholder(value), "{value:?} should be a placeholder");
        }
    }

    #[test]
    fn genuine_session_labels_and_custom_overrides_are_preserved() {
        for value in ["Asia", "London", "New York", "Overlap", "Pre-market"] {
            assert!(!is_session_placeholder(value), "{value:?} should be preserved");
        }
    }
}

pub(crate) fn trade_from(owner_id: String, id: String, input: TradeWrite) -> JournalTrade {
    let derived = crate::calculations::calculate_fx_metrics(
        &input.symbol,
        matches!(input.direction, JournalDirection::Long),
        input.quantity,
        input.entry_price,
        input.exit_price,
        input.stop_loss,
        input.commission,
        input.swap,
        input.other_fees,
        &input.pnl_currency.to_uppercase(),
        input.risk_amount,
    );
    // Manual entries are derived automatically. Imported/broker facts remain
    // authoritative so historical statements are never silently rewritten.
    let preserve_source_facts = input.source != JournalTradeSource::Manual;
    let gross_pnl = if preserve_source_facts {
        input.gross_pnl.or(derived.gross_pnl)
    } else {
        derived.gross_pnl.or(input.gross_pnl)
    };
    let net_pnl = if preserve_source_facts {
        input.net_pnl.or(derived.net_pnl)
    } else {
        derived.net_pnl.or(input.net_pnl)
    };
    let risk_amount = if preserve_source_facts {
        input.risk_amount.or(derived.risk_amount)
    } else {
        derived.risk_amount.or(input.risk_amount)
    };
    let r_multiple = if preserve_source_facts {
        input.r_multiple.or(derived.r_multiple)
    } else {
        derived.r_multiple.or(input.r_multiple)
    };
    // A non-empty session is an explicit source/manual override. Leave it
    // empty otherwise so analytics can derive it from opened_at using the
    // owner's current IANA session windows. This keeps historical auto labels
    // recalculable when preferences change.
    let session = input.session.filter(|value| !is_session_placeholder(value));
    JournalTrade {
        id,
        owner_id,
        journal_account_id: input.journal_account_id,
        setup_id: input.setup_id,
        symbol: input.symbol.trim().to_uppercase(),
        direction: input.direction,
        status: input.status,
        source: input.source,
        source_system: input.source_system,
        source_trade_id: input.source_trade_id,
        opened_at: input.opened_at,
        closed_at: input.closed_at,
        quantity: input.quantity,
        entry_price: input.entry_price,
        exit_price: input.exit_price,
        stop_loss: input.stop_loss,
        take_profit: input.take_profit,
        gross_pnl,
        commission: input.commission,
        swap: input.swap,
        other_fees: input.other_fees,
        net_pnl,
        pnl_currency: input.pnl_currency.to_uppercase(),
        risk_amount,
        r_multiple,
        session,
        timeframe: input.timeframe,
        timezone: input.timezone,
        mfe_r: input.mfe_r,
        mae_r: input.mae_r,
        notes: input.notes,
        tags: input.tags,
        setup_valid: input.setup_valid,
        rules_followed: input.rules_followed,
        emotional_trade: input.emotional_trade,
        mistake: input.mistake,
        mistake_notes: input.mistake_notes,
        discipline_score: input.discipline_score,
        acknowledged_warnings: input.acknowledged_warnings,
    }
}

fn bad_request(message: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({"error":{"code":"invalid_request","message":message.into()}})),
    )
        .into_response()
}
fn internal() -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error":{"code":"internal_error","message":"Internal server error"}}))).into_response()
}
fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({"error":{"code":"not_found","message":"Journal trade not found"}})),
    )
        .into_response()
}

pub async fn health() -> &'static str {
    "ok"
}
pub async fn ready(State(state): State<AppState>) -> Response {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(state.store.pool())
        .await
    {
        Ok(_) => (StatusCode::OK, Json(serde_json::json!({"status":"ready"}))).into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"status":"not_ready"})),
        )
            .into_response(),
    }
}

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Response {
    let claims = match owner(&state, &headers) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    if query
        .closed_from
        .zip(query.closed_to)
        .is_some_and(|(from, to)| from > to)
    {
        return bad_request("closed_from must be earlier than or equal to closed_to");
    }
    let list_query = JournalTradeListQuery {
        account_id: query.journal_account_id.clone(),
        symbol: query.symbol.clone(),
        setup_id: query.setup_id.clone(),
        closed_from: query.closed_from,
        closed_to: query.closed_to,
        limit: query.limit.unwrap_or(100),
        offset: query.offset.unwrap_or(0),
    };
    match state.store.list_journal_trades(&claims.sub, list_query).await {
        Ok(trades) => match with_effective_sessions(state.store.pool(), &claims.sub, trades).await {
            Ok(trades) => Json(serde_json::json!({"data":trades,"pagination":{"limit":query.limit.unwrap_or(100).clamp(1,500),"offset":query.offset.unwrap_or(0).max(0)}})).into_response(),
            Err(_) => internal(),
        },
        Err(_) => internal(),
    }
}

pub async fn get_one(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let claims = match owner(&state, &headers) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match state.store.get_journal_trade(&claims.sub, &id).await {
        Ok(trade) => match with_effective_sessions(state.store.pool(), &claims.sub, vec![trade]).await {
            Ok(mut trades) => Json(serde_json::json!({"data":trades.pop()})).into_response(),
            Err(_) => internal(),
        },
        Err(persistence::PersistenceError::NotFound(_)) => not_found(),
        Err(_) => internal(),
    }
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<TradeWrite>,
) -> Response {
    let claims = match owner(&state, &headers) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let trade = trade_from(claims.sub, uuid::Uuid::new_v4().to_string(), input);
    if let Err(e) = trade.validate() {
        return bad_request(e.to_string());
    }
    if !owned_account(
        state.store.pool(),
        &trade.owner_id,
        &trade.journal_account_id,
    )
    .await
    {
        return not_found();
    }
    if let Some(setup_id) = trade.setup_id.as_deref() {
        if !owned_setup(state.store.pool(), &trade.owner_id, setup_id).await {
            return not_found();
        }
    }
    if let (Some(source_system), Some(source_trade_id)) = (
        trade.source_system.as_deref(),
        trade.source_trade_id.as_deref(),
    ) {
        let duplicate = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM journal_trades WHERE journal_account_id=$1 AND source_system=$2 AND source_trade_id=$3)",
        )
        .bind(&trade.journal_account_id)
        .bind(source_system)
        .bind(source_trade_id)
        .fetch_one(state.store.pool())
        .await
        .unwrap_or(false);
        if duplicate {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({"error":{"code":"duplicate_source_trade","message":"A trade with this source identity already exists"}})),
            )
                .into_response();
        }
    }
    match state.store.insert_journal_trade(&trade).await {
        Ok(()) => match state
            .store
            .get_journal_trade(&trade.owner_id, &trade.id)
            .await
        {
            Ok(created) => (
                StatusCode::CREATED,
                Json(serde_json::json!({"data":created})),
            )
                .into_response(),
            Err(persistence::PersistenceError::NotFound(_)) => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({"error":{"code":"duplicate_source_trade","message":"A trade with this source identity already exists"}})),
            )
                .into_response(),
            Err(_) => internal(),
        },
        Err(persistence::PersistenceError::Domain(e)) => bad_request(e.to_string()),
        Err(_) => internal(),
    }
}

pub async fn replace(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<TradeWrite>,
) -> Response {
    let claims = match owner(&state, &headers) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let trade = trade_from(claims.sub, id.clone(), input);
    if let Err(e) = trade.validate() {
        return bad_request(e.to_string());
    }
    if !owned_account(
        state.store.pool(),
        &trade.owner_id,
        &trade.journal_account_id,
    )
    .await
    {
        return not_found();
    }
    if let Some(setup_id) = trade.setup_id.as_deref() {
        if !owned_setup(state.store.pool(), &trade.owner_id, setup_id).await {
            return not_found();
        }
    }
    let result = update_trade(state.store.pool(), &trade).await;
    match result {
        Ok(false) => not_found(),
        Ok(true) => match state.store.get_journal_trade(&trade.owner_id, &id).await {
            Ok(updated) => Json(serde_json::json!({"data":updated})).into_response(),
            Err(_) => internal(),
        },
        Err(_) => internal(),
    }
}

#[derive(sqlx::FromRow)]
struct PreviousTradeExcursionInputs {
    symbol: String,
    direction: String,
    status: String,
    opened_at: DateTime<Utc>,
    closed_at: Option<DateTime<Utc>>,
    entry_price: Decimal,
    stop_loss: Option<Decimal>,
}

async fn update_trade(pool: &PgPool, trade: &JournalTrade) -> Result<bool, sqlx::Error> {
    let direction = match trade.direction {
        JournalDirection::Long => "long",
        JournalDirection::Short => "short",
    };
    let status = match trade.status {
        JournalTradeStatus::Open => "open",
        JournalTradeStatus::Closed => "closed",
        JournalTradeStatus::Cancelled => "cancelled",
    };
    let previous = sqlx::query_as::<_, PreviousTradeExcursionInputs>(
        "SELECT symbol,direction,status,opened_at,closed_at,entry_price,stop_loss FROM journal_trades WHERE owner_id=$1 AND id=$2",
    )
    .bind(&trade.owner_id)
    .bind(&trade.id)
    .fetch_optional(pool)
    .await?;
    let excursion_inputs_changed = previous.as_ref().is_some_and(|old| {
        old.symbol != trade.symbol
            || old.direction != direction
            || old.status != status
            || old.opened_at != trade.opened_at
            || old.closed_at != trade.closed_at
            || old.entry_price != trade.entry_price
            || old.stop_loss != trade.stop_loss
    });
    let source = match trade.source {
        JournalTradeSource::Manual => "manual",
        JournalTradeSource::Mt5 => "mt5",
        JournalTradeSource::LegacyImport => "legacy_import",
        JournalTradeSource::Other => "other",
    };
    let result = sqlx::query(r#"UPDATE journal_trades SET journal_account_id=$3, setup_id=$4, symbol=$5, direction=$6, status=$7, source=$8,
        source_system=$9, source_trade_id=$10, opened_at=$11, closed_at=$12, quantity=$13, entry_price=$14, exit_price=$15,
        stop_loss=$16, take_profit=$17, gross_pnl=$18, commission=$19, swap=$20, other_fees=$21, net_pnl=$22,
        pnl_currency=$23, risk_amount=$24, r_multiple=$25, session=$26, timeframe=$27, timezone=$28, mfe_r=$29, mae_r=$30, notes=$31, tags=$32, setup_valid=$33, rules_followed=$34, emotional_trade=$35, mistake=$36, mistake_notes=$37, discipline_score=$38, acknowledged_warnings=$39, updated_at=NOW()
        WHERE owner_id=$1 AND id=$2"#)
        .bind(&trade.owner_id).bind(&trade.id).bind(&trade.journal_account_id).bind(&trade.setup_id).bind(&trade.symbol)
        .bind(direction).bind(status).bind(source).bind(&trade.source_system).bind(&trade.source_trade_id)
        .bind(trade.opened_at).bind(trade.closed_at).bind(trade.quantity).bind(trade.entry_price).bind(trade.exit_price)
        .bind(trade.stop_loss).bind(trade.take_profit).bind(trade.gross_pnl).bind(trade.commission).bind(trade.swap)
        .bind(trade.other_fees).bind(trade.net_pnl).bind(&trade.pnl_currency).bind(trade.risk_amount).bind(trade.r_multiple).bind(&trade.session).bind(&trade.timeframe).bind(&trade.timezone).bind(trade.mfe_r).bind(trade.mae_r).bind(&trade.notes).bind(sqlx::types::Json(&trade.tags)).bind(trade.setup_valid).bind(trade.rules_followed).bind(trade.emotional_trade).bind(trade.mistake).bind(&trade.mistake_notes).bind(trade.discipline_score).bind(sqlx::types::Json(&trade.acknowledged_warnings))
        .execute(pool).await?;
    if result.rows_affected() == 1
        && trade.source == JournalTradeSource::Manual
        && excursion_inputs_changed
    {
        sqlx::query(
            "UPDATE journal_trades SET mfe_price=NULL, mae_price=NULL, mfe_r=NULL, mae_r=NULL, mfe_at=NULL, mae_at=NULL, mfe_source=NULL, mae_source=NULL, mfe_precision=NULL, mae_precision=NULL, source_metadata=source_metadata-'timeframe'-'provider'-'candle_count'-'coverage_start'-'coverage_end'-'method' WHERE owner_id=$1 AND id=$2",
        )
        .bind(&trade.owner_id)
        .bind(&trade.id)
        .execute(pool)
        .await?;
    }
    Ok(result.rows_affected() == 1)
}

pub async fn delete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let claims = match owner(&state, &headers) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match state.store.delete_journal_trade(&claims.sub, &id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => not_found(),
        Err(_) => internal(),
    }
}

async fn owned_account(pool: &PgPool, owner_id: &str, account_id: &str) -> bool {
    sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM journal_accounts WHERE owner_id=$1 AND id=$2 AND archived=FALSE)")
        .bind(owner_id).bind(account_id).fetch_one(pool).await.unwrap_or(false)
}
async fn owned_setup(pool: &PgPool, owner_id: &str, setup_id: &str) -> bool {
    sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM journal_setups WHERE owner_id=$1 AND id=$2 AND archived=FALSE)")
        .bind(owner_id).bind(setup_id).fetch_one(pool).await.unwrap_or(false)
}
