//! Authenticated, read-only trading dashboard queries.
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::FromRow;

use crate::AppState;
use domain::{Account, AccountEnvironment, AccountId, AccountState, AccountType, VenueId};

#[allow(clippy::result_large_err)]
async fn tenant(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<crate::workspace_api::WorkspacePrincipal, Response> {
    let principal = crate::workspace_api::principal(state, headers).await?;
    if !principal.can_read {
        return Err(error(
            StatusCode::NOT_FOUND,
            "not_found",
            "Workspace resource not found",
        ));
    }
    Ok(principal)
}

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({"error":{"code":code,"message":message}})),
    )
        .into_response()
}
fn internal() -> Response {
    error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal_error",
        "Unable to read trading dashboard data",
    )
}
fn not_found() -> Response {
    error(
        StatusCode::NOT_FOUND,
        "not_found",
        "Trading dashboard resource not found",
    )
}
fn dec(v: Decimal) -> String {
    v.to_string()
}
fn risk_status(
    configured: bool,
    kill_switch: bool,
    daily_loss_pct: Decimal,
    daily_loss_limit_pct: Option<Decimal>,
    drawdown_pct: Decimal,
    drawdown_limit_pct: Option<Decimal>,
) -> (&'static str, &'static str) {
    let daily_breach = daily_loss_limit_pct.is_some_and(|limit| daily_loss_pct >= limit);
    let drawdown_breach = drawdown_limit_pct.is_some_and(|limit| drawdown_pct >= limit);
    let tone = if kill_switch || daily_breach || drawdown_breach {
        "BREACH"
    } else if configured {
        "HEALTHY"
    } else {
        "WARNING"
    };
    (
        if configured {
            "HEALTHY"
        } else {
            "NOT_CONFIGURED"
        },
        tone,
    )
}

fn system_component_status(id: &str, database_healthy: bool) -> &'static str {
    match id {
        "api" => "HEALTHY",
        "database" if database_healthy => "HEALTHY",
        "database" => "ERROR",
        _ => "UNKNOWN",
    }
}

fn venue_connection_status(enabled: bool) -> &'static str {
    if enabled {
        "UNKNOWN"
    } else {
        "DISCONNECTED"
    }
}

fn status_case(v: &str) -> String {
    v.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<String>()
}

#[derive(Debug, FromRow)]
struct AccountRow {
    id: String,
    account_type: String,
    environment: Option<String>,
    environment_verification: String,
    environment_revision: i64,
    environment_verified_at: Option<DateTime<Utc>>,
    environment_verified_by: Option<String>,
    status: String,
    venue_id: String,
    venue_name: String,
    venue_enabled: bool,
    label: Option<String>,
    starting_capital: Decimal,
    balance: Decimal,
    equity: Decimal,
    used_margin: Decimal,
    open_position_count: i32,
    daily_realized_pnl: Decimal,
    realized_pnl: Option<Decimal>,
    peak_equity: Decimal,
    kill_switch: bool,
    updated_at: DateTime<Utc>,
}

async fn account_rows(
    state: &AppState,
    organization: &str,
    account_id: Option<&str>,
    workspace_id: &str,
    user_id: &str,
) -> Result<Vec<AccountRow>, sqlx::Error> {
    sqlx::query_as::<_,AccountRow>(r#"
        SELECT a.id,a.account_type,a.environment,a.environment_verification,a.environment_revision,
               a.environment_verified_at,a.environment_verified_by,a.status,a.venue_id,v.name AS venue_name,v.enabled AS venue_enabled,
               a.label,a.starting_capital,s.balance,s.equity,s.used_margin,s.open_position_count,
               s.daily_realized_pnl,(SELECT ps.realized_pnl FROM performance_snapshots ps WHERE ps.account_id=a.id ORDER BY ps.captured_at DESC LIMIT 1) AS realized_pnl,
               s.peak_equity,s.kill_switch,s.updated_at
        FROM organization_account_entitlements g
        JOIN accounts a ON a.id=g.account_id
        JOIN venues v ON v.id=a.venue_id
        JOIN account_states s ON s.account_id=a.id
        WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      ) AND ($4::TEXT IS NULL OR a.id=$4)
        ORDER BY a.created_at DESC
    "#).bind(organization).bind(workspace_id).bind(user_id).bind(account_id).fetch_all(state.store.pool()).await
}
fn account_json(a: AccountRow) -> serde_json::Value {
    let drawdown = if a.peak_equity > Decimal::ZERO {
        ((a.peak_equity - a.equity).max(Decimal::ZERO) / a.peak_equity * Decimal::from(100))
            .to_f64()
            .unwrap_or(0.0)
    } else {
        0.0
    };
    let risk_status = if a.kill_switch { "BREACH" } else { "WARNING" };
    let conn_status = venue_connection_status(a.venue_enabled);
    serde_json::json!({
        "id":a.id,"name":a.label.unwrap_or_else(||a.id.clone()),
        "type":status_case(&a.account_type),"venueId":a.venue_id,"venueName":a.venue_name,
        "environment":a.environment,"environmentVerification":a.environment_verification,
        "environmentRevision":a.environment_revision,"environmentVerifiedAt":a.environment_verified_at,
        "environmentVerifiedBy":a.environment_verified_by,"startingCapital":dec(a.starting_capital),"balance":dec(a.balance),"equity":dec(a.equity),
        "availableCapital":dec((a.equity-a.used_margin).max(Decimal::ZERO)),
        "dailyPnl":dec(a.daily_realized_pnl),"unrealizedPnl":dec(a.equity-a.balance),
        "realizedPnl":a.realized_pnl.map(dec),"drawdownPct":drawdown,
        "openPositionCount":a.open_position_count,"status":status_case(&a.status),
        "riskStatus":risk_status,"connectionStatus":conn_status,
        "lastUpdatedAt":a.updated_at
    })
}
use rust_decimal::prelude::ToPrimitive;

#[derive(Debug, Deserialize)]
pub struct PaperAccountWrite {
    pub name: String,
    pub initial_capital: Decimal,
    #[serde(default)]
    pub initial_equity: Option<Decimal>,
    pub environment: AccountEnvironment,
}

pub async fn create_paper_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<PaperAccountWrite>,
) -> Response {
    let principal = match crate::organizations_api::authorize(
        &state,
        &headers,
        crate::organizations_api::Permission::Owner,
    )
    .await
    {
        Ok(v) => v,
        Err(response) => return response,
    };
    let workspace_principal = match crate::workspace_api::principal(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    if workspace_principal.organization_id != principal.organization_id
        || workspace_principal.user_id != principal.user_id
    {
        return not_found();
    }
    if !workspace_principal.can_trade {
        return error(
            StatusCode::FORBIDDEN,
            "workspace_permission_denied",
            "Workspace role does not permit account creation",
        );
    }
    let organization_id = principal.organization_id;
    let actor_id = principal.user_id;
    let workspace_id = workspace_principal.workspace_id;
    let name = input.name.trim();
    let initial_equity = input.initial_equity.unwrap_or(input.initial_capital);
    if name.is_empty() || name.len() > 80 || input.initial_capital <= Decimal::ZERO || initial_equity <= Decimal::ZERO {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_account",
            "Name must be 1–80 characters and initial_capital must be positive.",
        );
    }

    let now = Utc::now();
    let account_id = match AccountId::new(uuid::Uuid::new_v4().to_string()) {
        Ok(id) => id,
        Err(_) => return internal(),
    };
    let venue_id = match VenueId::new("simulated") {
        Ok(id) => id,
        Err(_) => return internal(),
    };
    if input.environment != AccountEnvironment::Paper {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_environment",
            "Paper account creation requires environment PAPER.",
        );
    }
    let account = Account::new(
        account_id.clone(),
        AccountType::Simulated,
        venue_id.clone(),
        input.environment,
        now,
    );
    let mut account_state = match AccountState::new(account_id.clone(), input.initial_capital, now) {
        Ok(state) => state,
        Err(_) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_capital",
                "initial_capital must be positive.",
            );
        }
    };
    account_state.equity = initial_equity;
    account_state.peak_equity = input.initial_capital.max(initial_equity);
    if state
        .store
        .create_paper_account_for_owner_in_workspace(
            &organization_id,
            &actor_id,
            &workspace_id,
            &account,
            input.initial_capital,
            name,
            &account_state,
        )
        .await
        .is_err()
    {
        return internal();
    }

    (
        StatusCode::CREATED,
        Json(serde_json::json!({"data":{
            "id":account_id.as_str(),"name":name,"type":"Simulated","venueId":"simulated",
            "venueName":"Paper Simulator","environment":input.environment,"environmentVerification":"UNVERIFIED",
            "environmentRevision":1,"environmentVerifiedAt":null,"environmentVerifiedBy":null,"balance":dec(input.initial_capital),
            "equity":dec(initial_equity),"availableCapital":dec(initial_equity),
            "dailyPnl":"0","unrealizedPnl":"0","realizedPnl":null,"drawdownPct":0.0,
            "openPositionCount":0,"status":"Active","riskStatus":"WARNING","connectionStatus":"UNKNOWN"
        }})),
    ).into_response()
}

pub async fn accounts(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();
    match account_rows(&state, &owner, None, &workspace_id, &user_id).await {
        Ok(rows) => {
            Json(serde_json::json!({"data":rows.into_iter().map(account_json).collect::<Vec<_>>()}))
                .into_response()
        }
        Err(_) => internal(),
    }
}
pub async fn account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();
    match account_rows(&state, &owner, Some(&id), &workspace_id, &user_id).await {
        Ok(mut rows) => match rows.pop() {
            Some(row) => Json(serde_json::json!({"data":account_json(row)})).into_response(),
            None => not_found(),
        },
        Err(_) => internal(),
    }
}



#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperAccountUpdate {
    pub name: String,
    pub capital: Decimal,
    pub equity: Decimal,
}

/// Update manually managed PAPER account capital and equity.
pub async fn update_paper_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<PaperAccountUpdate>,
) -> Response {
    let principal = match crate::organizations_api::authorize(
        &state, &headers, crate::organizations_api::Permission::Owner
    ).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let workspace = match crate::workspace_api::principal(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    if workspace.organization_id != principal.organization_id || workspace.user_id != principal.user_id {
        return not_found();
    }
    if !workspace.can_trade {
        return error(StatusCode::FORBIDDEN, "workspace_permission_denied", "Workspace role does not permit account updates");
    }
    let name = input.name.trim();
    if name.is_empty() || name.len() > 80 || input.capital <= Decimal::ZERO || input.equity <= Decimal::ZERO {
        return error(StatusCode::BAD_REQUEST, "invalid_account", "Name must be 1–80 characters and capital and equity must be positive.");
    }

    let mut tx = match state.store.pool().begin().await {
        Ok(tx) => tx,
        Err(_) => return internal(),
    };
    let account = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT a.account_type,a.environment FROM accounts a JOIN organization_account_entitlements g ON g.account_id=a.id WHERE a.id=$1 AND g.organization_id=$2 AND g.status='ACTIVE' FOR UPDATE OF a,g"
    ).bind(&id).bind(&principal.organization_id).fetch_optional(&mut *tx).await;
    let Some((account_type, environment)) = (match account {
        Ok(v) => v,
        Err(_) => return internal(),
    }) else { return not_found(); };

    if account_type != "simulated" || environment.as_deref() != Some("PAPER") {
        return error(StatusCode::CONFLICT, "account_not_manually_editable", "Only manually managed PAPER accounts can be edited. Broker-connected accounts are updated from their broker.");
    }
    let assigned: bool = match sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM workspace_account_assignments WHERE account_id=$1 AND organization_id=$2 AND workspace_id=$3)"
    ).bind(&id).bind(&principal.organization_id).bind(&workspace.workspace_id).fetch_one(&mut *tx).await {
        Ok(v) => v,
        Err(_) => return internal(),
    };
    if !assigned { return not_found(); }

    if sqlx::query("UPDATE accounts SET label=$2,starting_capital=$3 WHERE id=$1")
        .bind(&id).bind(name).bind(input.capital).execute(&mut *tx).await.is_err() {
        return internal();
    }
    if sqlx::query("UPDATE account_states SET balance=$2,equity=$3,peak_equity=GREATEST(peak_equity,$3),updated_at=$4 WHERE account_id=$1")
        .bind(&id).bind(input.capital).bind(input.equity).bind(Utc::now()).execute(&mut *tx).await.is_err() {
        return internal();
    }
    if tx.commit().await.is_err() { return internal(); }
    Json(serde_json::json!({"data":{"id":id,"name":name,"startingCapital":dec(input.capital),"balance":dec(input.capital),"equity":dec(input.equity)}})).into_response()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecommissionAccountRequest {
    pub confirmation_name: String,
    pub reason: String,
}

/// Decommission an account from the active organization/workspace without
/// destroying its financial or execution history. Safety checks run inside a
/// transaction; broker-bound accounts must be unlinked first.
pub async fn decommission_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<DecommissionAccountRequest>,
) -> Response {
    let principal = match crate::organizations_api::authorize(
        &state, &headers, crate::organizations_api::Permission::Owner
    ).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let workspace = match crate::workspace_api::principal(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    if workspace.organization_id != principal.organization_id || workspace.user_id != principal.user_id {
        return not_found();
    }
    if input.reason.trim().is_empty() || input.reason.len() > 1000 {
        return error(StatusCode::BAD_REQUEST, "invalid_request", "A decommission reason is required.");
    }
    let mut tx = match state.store.pool().begin().await {
        Ok(tx) => tx,
        Err(_) => return internal(),
    };
    // Match the advisory lock used by execution-state and workspace-assignment triggers.
    if sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 78123))").bind(&id).execute(&mut *tx).await.is_err() {
        return internal();
    }
    let row = sqlx::query_as::<_, (String, String, i64, i64)>(
        "SELECT a.label,a.environment,g.revision,a.account_revision FROM accounts a JOIN organization_account_entitlements g ON g.account_id=a.id WHERE a.id=$1 AND g.organization_id=$2 AND g.status='ACTIVE' FOR UPDATE OF a,g"
    ).bind(&id).bind(&principal.organization_id).fetch_optional(&mut *tx).await;
    let Some((label, environment, entitlement_revision, account_revision)) = (match row {
        Ok(v) => v,
        Err(_) => return internal(),
    }) else { return not_found(); };
    let account_name = if label.trim().is_empty() { id.clone() } else { label };
    if input.confirmation_name.trim() != account_name {
        return error(StatusCode::BAD_REQUEST, "confirmation_mismatch", "Enter the exact account name to confirm removal.");
    }
    let assigned: bool = match sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM workspace_account_assignments WHERE account_id=$1 AND organization_id=$2 AND workspace_id=$3)"
    ).bind(&id).bind(&principal.organization_id).bind(&workspace.workspace_id).fetch_one(&mut *tx).await {
        Ok(v) => v, Err(_) => return internal()
    };
    if !assigned { return not_found(); }

    let open_positions: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM positions WHERE account_id=$1 AND quantity>0"
    ).bind(&id).fetch_one(&mut *tx).await { Ok(v)=>v, Err(_)=>return internal() };
    if open_positions > 0 {
        return error(StatusCode::CONFLICT, "account_has_open_positions", "Close all open positions before removing this account.");
    }
    let working_orders: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders WHERE account_id=$1 AND UPPER(status) NOT IN ('FILLED','CANCELLED','CANCELED','REJECTED','EXPIRED','CLOSED')"
    ).bind(&id).fetch_one(&mut *tx).await { Ok(v)=>v, Err(_)=>return internal() };
    if working_orders > 0 {
        return error(StatusCode::CONFLICT, "account_has_working_orders", "Cancel or resolve all pending, submitted, or partially filled orders before removing this account.");
    }
    let active_strategies: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM strategy_deployments WHERE account_id=$1 AND enabled=TRUE"
    ).bind(&id).fetch_one(&mut *tx).await { Ok(v)=>v, Err(_)=>return internal() };
    if active_strategies > 0 {
        return error(StatusCode::CONFLICT, "account_has_active_strategies", "Disable all active strategy deployments before removing this account.");
    }
    let active_worker_assignments: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM broker_worker_assignments WHERE quant_account_id=$1 AND status='ACTIVE'"
    ).bind(&id).fetch_one(&mut *tx).await { Ok(v)=>v, Err(_)=>return internal() };
    let active_worker_leases: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM broker_worker_leases WHERE quant_account_id=$1 AND released_at IS NULL AND lease_until>NOW()"
    ).bind(&id).fetch_one(&mut *tx).await { Ok(v)=>v, Err(_)=>return internal() };
    if active_worker_assignments > 0 || active_worker_leases > 0 {
        return error(StatusCode::CONFLICT, "account_has_active_worker", "Stop and revoke the account's worker assignment and release its active lease before removing this account.");
    }
    let broker_linked: bool = match sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM trading_account_broker_bindings WHERE quant_account_id=$1 AND status <> 'REVOKED')"
    ).bind(&id).fetch_one(&mut *tx).await { Ok(v)=>v, Err(_)=>return internal() };
    if broker_linked {
        return error(StatusCode::CONFLICT, "account_still_linked", "Revoke or unlink the broker binding first. Historical broker identity and verification evidence will be retained.");
    }
    let next_revision = match entitlement_revision.checked_add(1) {
        Some(v)=>v, None=>return internal()
    };
    if sqlx::query("UPDATE organization_account_entitlements SET status='REVOKED',revision=$3,updated_by=$4,reason=$5,updated_at=NOW() WHERE account_id=$1 AND organization_id=$2 AND revision=$6")
        .bind(&id).bind(&principal.organization_id).bind(next_revision).bind(&principal.user_id).bind(input.reason.trim()).bind(entitlement_revision)
        .execute(&mut *tx).await.is_err() { return internal(); }
    if sqlx::query("INSERT INTO organization_account_entitlement_events(account_id,actor_user_id,previous_organization_id,next_organization_id,previous_status,next_status,account_revision,entitlement_revision,reason) VALUES($1,$2,$3,$3,'ACTIVE','REVOKED',$4,$5,$6)")
        .bind(&id).bind(&principal.user_id).bind(&principal.organization_id).bind(account_revision).bind(next_revision).bind(input.reason.trim())
        .execute(&mut *tx).await.is_err() { return internal(); }
    if sqlx::query("DELETE FROM workspace_account_assignments WHERE account_id=$1 AND organization_id=$2 AND workspace_id=$3")
        .bind(&id).bind(&principal.organization_id).bind(&workspace.workspace_id).execute(&mut *tx).await.is_err() { return internal(); }
    if tx.commit().await.is_err() { return internal(); }
    Json(serde_json::json!({"data":{"accountId":id,"status":"REVOKED","environment":environment,"historyPreserved":true}})).into_response()
}

pub async fn portfolio(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();

    let totals = sqlx::query_as::<
        _,
        (
            Option<Decimal>,
            Option<Decimal>,
            Option<Decimal>,
            Option<Decimal>,
            Option<Decimal>,
            Option<Decimal>,
            Option<Decimal>,
        ),
    >(r#"
      SELECT COALESCE(SUM(s.equity),0),COALESCE(SUM(s.balance),0),
             COALESCE(SUM(s.equity-s.used_margin),0),COALESCE(SUM(s.daily_realized_pnl),0),
             COALESCE(SUM(s.equity-s.balance),0),COALESCE(SUM(a.starting_capital),0),
             COALESCE(MAX(CASE WHEN s.peak_equity>0 THEN (s.peak_equity-s.equity)/s.peak_equity*100 ELSE 0 END),0)
      FROM organization_account_entitlements g
      JOIN accounts a ON a.id=g.account_id
      JOIN account_states s ON s.account_id=a.id
      WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      )
    "#)
    .bind(&owner)
    .bind(&workspace_id)
    .bind(&user_id)
    .fetch_one(state.store.pool())
    .await;

    let (equity, balance, available, daily, unrealized, starting, drawdown) = match totals {
        Ok((e, b, av, d, u, st, dd)) => (
            e.unwrap_or_default(),
            b.unwrap_or_default(),
            av.unwrap_or_default(),
            d.unwrap_or_default(),
            u.unwrap_or_default(),
            st.unwrap_or_default(),
            dd.unwrap_or_default(),
        ),
        Err(_) => return internal(),
    };

    let realized = sqlx::query_scalar::<_, Option<Decimal>>(r#"
      SELECT CASE WHEN COUNT(*)=COUNT(latest.realized_pnl) THEN SUM(latest.realized_pnl) ELSE NULL END
      FROM organization_account_entitlements g
      JOIN accounts a ON a.id=g.account_id
      LEFT JOIN LATERAL (
        SELECT ps.realized_pnl FROM performance_snapshots ps
        WHERE ps.account_id=a.id ORDER BY ps.captured_at DESC LIMIT 1
      ) latest ON TRUE
      WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      )
    "#)
    .bind(&owner)
    .bind(&workspace_id)
    .bind(&user_id)
    .fetch_one(state.store.pool())
    .await;
    let realized = match realized {
        Ok(value) => value,
        Err(_) => return internal(),
    };

    let series = sqlx::query_as::<_, (DateTime<Utc>, Decimal, Decimal, Decimal)>(
        r#"
      WITH per_account_hour AS (
        SELECT DISTINCT ON (ps.account_id, date_trunc('hour', ps.captured_at))
          ps.account_id,date_trunc('hour', ps.captured_at) AS captured_at,
          ps.equity,ps.realized_pnl,ps.drawdown_pct
        FROM performance_snapshots ps
        JOIN organization_account_entitlements g ON g.account_id=ps.account_id
        WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      )
        ORDER BY ps.account_id,date_trunc('hour', ps.captured_at),ps.captured_at DESC
      )
      SELECT captured_at,SUM(equity),SUM(realized_pnl),MAX(drawdown_pct)
      FROM per_account_hour GROUP BY captured_at ORDER BY captured_at DESC LIMIT 100
    "#,
    )
    .bind(&owner)
    .bind(&workspace_id)
    .bind(&user_id)
    .fetch_all(state.store.pool())
    .await;
    let series = match series {
        Ok(value) => value,
        Err(_) => return internal(),
    };
    let equity_series = series
        .into_iter()
        .rev()
        .map(|(time, eq, pnl, dd)| {
            serde_json::json!({
                "time":time,"equity":dec(eq),"realizedPnl":dec(pnl),
                "drawdownPct":dd.to_f64().unwrap_or(0.0)
            })
        })
        .collect::<Vec<_>>();

    let gross = sqlx::query_scalar::<_, Option<Decimal>>(
        r#"
      SELECT SUM(ABS(p.quantity*p.mark_price))
      FROM positions p JOIN organization_account_entitlements g ON g.account_id=p.account_id
      WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      )
    "#,
    )
    .bind(&owner)
    .bind(&workspace_id)
    .bind(&user_id)
    .fetch_one(state.store.pool())
    .await;
    let gross = match gross {
        Ok(value) => value.unwrap_or_default(),
        Err(_) => return internal(),
    };

    let net = sqlx::query_scalar::<_, Option<Decimal>>(r#"
      SELECT SUM(CASE WHEN p.side='long' THEN p.quantity*p.mark_price ELSE -(p.quantity*p.mark_price) END)
      FROM positions p JOIN organization_account_entitlements g ON g.account_id=p.account_id
      WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      )
    "#)
    .bind(&owner)
    .bind(&workspace_id)
    .bind(&user_id)
    .fetch_one(state.store.pool())
    .await;
    let net = match net {
        Ok(value) => value.unwrap_or_default(),
        Err(_) => return internal(),
    };

    let max_drawdown = sqlx::query_scalar::<_, Option<Decimal>>(
        r#"
      SELECT MAX(ps.drawdown_pct)
      FROM performance_snapshots ps JOIN organization_account_entitlements g ON g.account_id=ps.account_id
      WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      )
    "#,
    )
    .bind(&owner)
    .bind(&workspace_id)
    .bind(&user_id)
    .fetch_one(state.store.pool())
    .await;
    let max_drawdown = match max_drawdown {
        Ok(value) => value.and_then(|v| v.to_f64()),
        Err(_) => return internal(),
    };

    let cumulative_return = if starting > Decimal::ZERO {
        ((equity - starting) / starting * Decimal::from(100))
            .to_f64()
            .unwrap_or(0.0)
    } else {
        0.0
    };

    Json(serde_json::json!({"data":{
      "totalEquity":dec(equity),"balance":dec(balance),"availableCapital":dec(available),
      "dailyPnl":dec(daily),"unrealizedPnl":dec(unrealized),"realizedPnl":realized.map(dec),
      "cumulativeReturnPct":cumulative_return,"drawdownPct":drawdown.to_f64().unwrap_or(0.0),
      "maxDrawdownPct":max_drawdown,"grossExposure":dec(gross),"netExposure":dec(net),
      "exposurePct":if equity>Decimal::ZERO{(gross/equity*Decimal::from(100)).to_f64().unwrap_or(0.0)}else{0.0},
      "equitySeries":equity_series,"pnlByStrategy":[],"pnlByInstrument":[]
    }})).into_response()
}

pub async fn positions(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();
    let rows=sqlx::query_as::<_,(String,String,String,String,Decimal,Decimal,Decimal,Decimal,DateTime<Utc>)>(r#"
      SELECT p.id,p.account_id,i.symbol,p.side,p.quantity,p.avg_entry_price,p.mark_price,p.realized_pnl,p.opened_at
      FROM positions p JOIN instruments i ON i.id=p.instrument_id
      JOIN organization_account_entitlements g ON g.account_id=p.account_id
      WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      ) AND p.quantity>0 ORDER BY p.opened_at DESC
    "#).bind(&owner).bind(&workspace_id).bind(&user_id).fetch_all(state.store.pool()).await;
    match rows { Ok(rows)=>Json(serde_json::json!({"data":rows.into_iter().map(|(id,account,symbol,side,qty,entry,mark,realized,opened)|{
      let unrealized=if side=="long"{(mark-entry)*qty}else{(entry-mark)*qty};
      serde_json::json!({"id":id,"accountId":account,"strategyId":null,"instrumentId":symbol,"side":if side=="long"{"Long"}else{"Short"},"quantity":dec(qty),"entryPrice":dec(entry),"markPrice":dec(mark),"unrealizedPnl":dec(unrealized),"realizedPnl":dec(realized),"exposure":dec((mark*qty).abs()),"riskPct":null,"openedAt":opened})
    }).collect::<Vec<_>>()})).into_response(),Err(_)=>internal()}
}

#[derive(Debug, Deserialize)]
pub struct ListLimit {
    pub limit: Option<i64>,
}
#[derive(Debug, FromRow)]
struct OrderRow {
    id: String,
    client_order_id: String,
    account_id: String,
    venue_id: String,
    strategy_id: String,
    trade_intent_id: Option<String>,
    symbol: String,
    side: String,
    order_type: String,
    time_in_force: String,
    quantity: Decimal,
    price: Option<Decimal>,
    filled_quantity: Decimal,
    status: String,
    created_at: DateTime<Utc>,
    submitted_at: Option<DateTime<Utc>>,
    updated_at: DateTime<Utc>,
}

pub async fn orders(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListLimit>,
) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let rows = sqlx::query_as::<_, OrderRow>(
        r#"
      SELECT o.id,o.client_order_id,o.account_id,o.venue_id,o.strategy_id,o.trade_intent_id,
             i.symbol,o.side,o.order_type,o.time_in_force,o.quantity,o.price,o.filled_quantity,
             o.status,o.created_at,o.submitted_at,o.updated_at
      FROM orders o JOIN instruments i ON i.id=o.instrument_id
      JOIN organization_account_entitlements g ON g.account_id=o.account_id
      WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      ) ORDER BY o.created_at DESC LIMIT $4
    "#,
    )
    .bind(&owner)
    .bind(&workspace_id)
    .bind(&user_id)
    .bind(limit)
    .fetch_all(state.store.pool())
    .await;
    match rows {
        Ok(rows) => Json(serde_json::json!({"data":rows.into_iter().map(|row|serde_json::json!({
            "id":row.id,"clientOrderId":row.client_order_id,"accountId":row.account_id,
            "venueId":row.venue_id,"strategyId":row.strategy_id,"tradeIntentId":row.trade_intent_id,
            "instrumentId":row.symbol,"side":status_case(&row.side),"orderType":status_case(&row.order_type),
            "timeInForce":status_case(&row.time_in_force),"quantity":dec(row.quantity),
            "price":row.price.map(dec),"filledQuantity":dec(row.filled_quantity),
            "status":status_case(&row.status),"createdAt":row.created_at,
            "submittedAt":row.submitted_at,"updatedAt":row.updated_at
        })).collect::<Vec<_>>()})).into_response(),
        Err(_) => internal(),
    }
}

pub async fn strategies(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();
    let rows=sqlx::query_as::<_,(String,String,String,String,bool,DateTime<Utc>,Option<String>)>(r#"
      SELECT d.id,s.name,d.strategy_version,d.account_id,d.enabled,d.created_at,a.environment
      FROM strategy_deployments d JOIN strategies s ON s.id=d.strategy_id JOIN accounts a ON a.id=d.account_id
      JOIN organization_account_entitlements g ON g.account_id=d.account_id
      WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      ) ORDER BY d.created_at DESC
    "#).bind(&owner).bind(&workspace_id).bind(&user_id).fetch_all(state.store.pool()).await;
    match rows {Ok(rows)=>Json(serde_json::json!({"data":rows.into_iter().map(|(id,name,version,account,enabled,created,environment)|serde_json::json!({
      "id":id,"name":name,"version":version,"status":if enabled{environment.as_deref().unwrap_or("UNCLASSIFIED")}else{"STOPPED"},"environment":environment,
      "instrumentId":null,"signals":null,"trades":null,"returnPct":null,"sharpe":null,"maxDrawdownPct":null,"winRatePct":null,"profitFactor":null,
      "description":format!("Deployment for account {account}; strategy performance metrics are not yet persisted."),"configuration":[],"recentIntentIds":[],"createdAt":created
    })).collect::<Vec<_>>()})).into_response(),Err(_)=>internal()}
}

pub async fn risk(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();
    let row=sqlx::query_as::<_,(Option<Decimal>,Option<Decimal>,Option<Decimal>,Option<bool>,i64,Option<Decimal>,Option<Decimal>)>(r#"
      WITH owned AS (
        SELECT g.account_id,s.daily_realized_pnl,s.balance,s.equity,s.peak_equity,s.kill_switch
        FROM organization_account_entitlements g JOIN account_states s ON s.account_id=g.account_id WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      )
      ), limits AS (
        SELECT MIN(NULLIF(rp.policy_json->>'max_daily_loss_pct','')::NUMERIC) AS daily_limit,
               MIN(NULLIF(rp.policy_json->>'max_drawdown_pct','')::NUMERIC) AS dd_limit
        FROM organization_account_entitlements g
        JOIN strategy_deployments d ON d.account_id=g.account_id
        JOIN risk_profiles rp ON rp.id=d.risk_profile_id WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      )
      )
      SELECT COALESCE(SUM(o.daily_realized_pnl),0),COALESCE(SUM(o.balance),0),
        COALESCE(MAX(CASE WHEN o.peak_equity>0 THEN (o.peak_equity-o.equity)/o.peak_equity*100 ELSE 0 END),0),
        BOOL_OR(o.kill_switch),COUNT(*),limits.daily_limit,limits.dd_limit
      FROM owned o CROSS JOIN limits GROUP BY limits.daily_limit,limits.dd_limit
    "#).bind(&owner).bind(&workspace_id).bind(&user_id).fetch_optional(state.store.pool()).await;
    let (daily, balance, dd, kill, count, daily_limit, dd_limit) = match row {
        Ok(Some(r)) => r,
        Ok(None) => (
            Some(Decimal::ZERO),
            Some(Decimal::ZERO),
            Some(Decimal::ZERO),
            Some(false),
            0,
            None,
            None,
        ),
        Err(_) => return internal(),
    };
    let daily = daily.unwrap_or_default();
    let balance = balance.unwrap_or_default();
    let dd = dd.unwrap_or_default();
    let kill = kill.unwrap_or(false);
    let daily_loss = if balance > Decimal::ZERO {
        (-daily).max(Decimal::ZERO) / balance * Decimal::from(100)
    } else {
        Decimal::ZERO
    };
    // Configuration state is distinct from service availability. Do not report
    // DISCONNECTED/DEGRADED merely because a user has not configured accounts.
    let configured = count > 0 && (daily_limit.is_some() || dd_limit.is_some());
    let (engine_status, tone) =
        risk_status(configured, kill, daily_loss, daily_limit, dd, dd_limit);
    Json(serde_json::json!({"data":{
      "engineStatus":engine_status,
      "dailyLossPct":daily_loss.to_f64().unwrap_or(0.0),
      "dailyLossLimitPct":daily_limit.and_then(|v|v.to_f64()),
      "maxDrawdownPct":dd.to_f64().unwrap_or(0.0),
      "maxDrawdownLimitPct":dd_limit.and_then(|v|v.to_f64()),
      "openRiskPct":null,"exposurePct":null,
      "killSwitch":kill,"tone":tone,"hierarchy":[]
    }}))
    .into_response()
}

pub async fn risk_decisions(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();
    let rows=sqlx::query_as::<_,(i64,DateTime<Utc>,String,String,String,String,Option<Decimal>,Option<Decimal>,String,Option<String>)>(r#"
      SELECT r.id,r.created_at,r.trade_intent_id,ti.strategy_id,ti.instrument_id,r.account_id,ti.target_quantity,r.quantity,r.decision_type,r.reason
      FROM risk_decisions r JOIN trade_intents ti ON ti.id=r.trade_intent_id
      JOIN organization_account_entitlements g ON g.account_id=r.account_id WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      ) ORDER BY r.created_at DESC LIMIT 100
    "#).bind(&owner).bind(&workspace_id).bind(&user_id).fetch_all(state.store.pool()).await;
    match rows{Ok(rows)=>Json(serde_json::json!({"data":rows.into_iter().map(|(id,time,intent,strategy,instrument,account,requested,approved,decision,reason)|serde_json::json!({
      "id":id.to_string(),"time":time,"tradeIntentId":intent,"strategyId":strategy,"instrumentId":instrument,"accountId":account,
      "requestedQuantity":requested.map(dec),"approvedQuantity":approved.map(dec),"decision":match decision.as_str(){"approved"=>"APPROVED","resized"=>"RESIZED","rejected"=>"REJECTED",_=>"HALTED"},"reason":reason.unwrap_or_default()
    })).collect::<Vec<_>>()})).into_response(),Err(_)=>internal()}
}

pub async fn events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListLimit>,
) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let rows=sqlx::query_as::<_,(i64,Option<String>,Option<String>,String,serde_json::Value,DateTime<Utc>,String,String,String)>(r#"
      SELECT e.id,e.order_id,e.venue_id,e.event_type,e.payload_json,e.created_at,o.account_id,o.strategy_id,i.symbol FROM execution_events e
      JOIN orders o ON o.id=e.order_id JOIN instruments i ON i.id=o.instrument_id JOIN organization_account_entitlements g ON g.account_id=o.account_id
      WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      ) ORDER BY e.created_at DESC LIMIT $4
    "#).bind(&owner).bind(&workspace_id).bind(&user_id).bind(limit).fetch_all(state.store.pool()).await;
    match rows{Ok(rows)=>Json(serde_json::json!({"data":rows.into_iter().map(|(id,order,venue,kind,payload,time,account,strategy,instrument)|serde_json::json!({
      "id":id.to_string(),"timestamp":time,"type":status_case(&kind),"entity":order,"accountId":account,"strategyId":strategy,"instrumentId":instrument,"status":"RECORDED","detail":"Trading activity recorded","payload":payload,"correlationId":venue
    })).collect::<Vec<_>>()})).into_response(),Err(_)=>internal()}
}

pub async fn reconciliation(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();
    let rows=sqlx::query_as::<_,(String,String,DateTime<Utc>,serde_json::Value)>(r#"
      SELECT r.account_id,r.terminal_id,r.captured_at,r.snapshot FROM mt5_bridge_reconciliation_snapshots r
      JOIN organization_account_entitlements g ON g.account_id=r.account_id WHERE g.organization_id=$1 AND g.status='ACTIVE' AND EXISTS (
          SELECT 1
            FROM workspace_account_assignments wa_scope
            JOIN workspaces w_scope ON w_scope.id=wa_scope.workspace_id AND w_scope.organization_id=wa_scope.organization_id
            JOIN organizations o_scope ON o_scope.id=wa_scope.organization_id
            JOIN organization_memberships m_scope ON m_scope.organization_id=o_scope.id
            LEFT JOIN workspace_access_grants g_scope ON g_scope.organization_id=o_scope.id AND g_scope.workspace_id=w_scope.id AND g_scope.user_id=m_scope.user_id
           WHERE wa_scope.organization_id=g.organization_id
             AND wa_scope.account_id=g.account_id
             AND wa_scope.workspace_id=$2
             AND w_scope.status='ACTIVE'
             AND o_scope.status='ACTIVE'
             AND m_scope.user_id=$3
             AND m_scope.status='ACTIVE'
             AND (m_scope.role IN ('OWNER','ADMIN') OR g_scope.status='ACTIVE')
      )
      ORDER BY r.created_at DESC LIMIT 1
    "#).bind(&owner).bind(&workspace_id).bind(&user_id).fetch_optional(state.store.pool()).await;
    match rows{Ok(Some((account,terminal,time,snapshot)))=>Json(serde_json::json!({"data":{"accountId":account,"venueId":terminal,"status":"ALERT","lines":[],"alerts":[{"title":"Reconciliation snapshot available","detail":"Snapshot data is available; live venue comparison is not exposed by this API.","action":"ALERT_ONLY"}],"lastRunAt":time,"snapshot":snapshot}})).into_response(),
      Ok(None)=>Json(serde_json::json!({"data":{"accountId":null,"venueId":null,"status":"ALERT","lines":[],"alerts":[{"title":"No reconciliation snapshot","detail":"No authorized reconciliation snapshot is available.","action":"ALERT_ONLY"}],"lastRunAt":null}})).into_response(),Err(_)=>internal()}
}

pub async fn system_components(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let _principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let db = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(state.store.pool())
        .await
        .is_ok();
    let components = vec![
        ("api", "EdgeNest API"),
        ("database", "PostgreSQL"),
        ("risk", "Risk controls"),
        ("oms", "Order management"),
        ("market-data", "Market data"),
        ("venue", "Broker connectivity"),
        ("reconciliation", "Trade reconciliation"),
    ];
    Json(
        serde_json::json!({"data":components.into_iter().map(|(id,name)|serde_json::json!({
        "id":id,
        "name":name,
        "status":system_component_status(id, db),
        "uptime":null,
        "lastHeartbeat":null,
        "latencyMs":null,
        "errorCount":null
    })).collect::<Vec<_>>()}),
    )
    .into_response()
}
pub async fn system_pipeline(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let principal = match tenant(&state, &headers).await {
        Ok(v) => v,
        Err(response) => return response,
    };
    let owner = principal.organization_id.clone();
    let workspace_id = principal.workspace_id.clone();
    let user_id = principal.user_id.clone();

    let account_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM organization_account_entitlements WHERE organization_id=$1 AND status='ACTIVE'",
    )
    .bind(&owner)
    .bind(&workspace_id)
    .bind(&user_id)
    .fetch_one(state.store.pool())
    .await;

    let account_count = match account_count {
        Ok(count) => count,
        Err(_) => return internal(),
    };

    // There is no persisted end-to-end pipeline telemetry yet. Return an honest
    // empty state when the user has no accounts, and UNKNOWN (not DEGRADED) when
    // account-specific activity cannot be measured.
    if account_count == 0 {
        return Json(serde_json::json!({"data":[]})).into_response();
    }

    let stages = [
        ("market-data", "Market updates"),
        ("strategy", "Strategy signals"),
        ("risk", "Risk checks"),
        ("orders", "Order activity"),
        ("venue", "Broker execution"),
        ("reconciliation", "Trade reconciliation"),
    ];
    Json(
        serde_json::json!({"data":stages.iter().map(|(id,label)|serde_json::json!({
        "id":id,
        "label":label,
        "status":"UNKNOWN",
        "lastActivity":null,
        "metric":"Activity status is not available yet",
        "href":"/system"
    })).collect::<Vec<_>>()}),
    )
    .into_response()
}
#[cfg(test)]
mod tests {
    use super::{account_json, status_case, AccountRow, PaperAccountWrite};
    use chrono::Utc;
    use rust_decimal::Decimal;

    fn account_row(environment: Option<&str>, verification: &str) -> AccountRow {
        AccountRow {
            id: "account-1".into(),
            account_type: "simulated".into(),
            environment: environment.map(str::to_string),
            environment_verification: verification.into(),
            environment_revision: 0,
            environment_verified_at: None,
            environment_verified_by: None,
            status: "active".into(),
            venue_id: "simulated".into(),
            venue_name: "Simulator".into(),
            venue_enabled: false,
            label: None,
            starting_capital: Decimal::ZERO,
            balance: Decimal::ZERO,
            equity: Decimal::ZERO,
            used_margin: Decimal::ZERO,
            open_position_count: 0,
            daily_realized_pnl: Decimal::ZERO,
            realized_pnl: None,
            peak_equity: Decimal::ZERO,
            kill_switch: false,
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn dashboard_preserves_unclassified_and_legacy_environment_states() {
        let unclassified = account_json(account_row(None, "UNCLASSIFIED"));
        assert!(unclassified["environment"].is_null());
        assert_eq!(unclassified["environmentVerification"], "UNCLASSIFIED");
        let legacy = account_json(account_row(Some("PAPER"), "UNVERIFIED_LEGACY"));
        assert_eq!(legacy["environment"], "PAPER");
        assert_eq!(legacy["environmentVerification"], "UNVERIFIED_LEGACY");
    }

    #[test]
    fn paper_account_api_requires_an_explicit_environment() {
        let complete = serde_json::from_value::<PaperAccountWrite>(serde_json::json!({
            "name": "Paper test",
            "initial_capital": "1000",
            "initial_equity": "5000",
            "environment": "PAPER"
        }));
        assert!(complete.is_ok());
        assert_eq!(complete.unwrap().initial_equity, Some(Decimal::from(5000)));
        let missing = serde_json::from_value::<PaperAccountWrite>(serde_json::json!({
            "name": "Paper test",
            "initial_capital": "1000"
        }));
        assert!(missing.is_err());
    }

    #[test]
    fn risk_status_distinguishes_unconfigured_from_breach() {
        assert_eq!(
            super::risk_status(false, false, Decimal::ZERO, None, Decimal::ZERO, None),
            ("NOT_CONFIGURED", "WARNING")
        );
        assert_eq!(
            super::risk_status(
                true,
                false,
                Decimal::from(2),
                Some(Decimal::from(5)),
                Decimal::from(1),
                Some(Decimal::from(10))
            ),
            ("HEALTHY", "HEALTHY")
        );
        assert_eq!(
            super::risk_status(
                true,
                false,
                Decimal::from(5),
                Some(Decimal::from(5)),
                Decimal::ZERO,
                None
            ),
            ("HEALTHY", "BREACH")
        );
        assert_eq!(
            super::risk_status(true, true, Decimal::ZERO, None, Decimal::ZERO, None),
            ("HEALTHY", "BREACH")
        );
    }

    #[test]
    fn system_health_reports_only_observed_components() {
        assert_eq!(super::system_component_status("api", false), "HEALTHY");
        assert_eq!(super::system_component_status("database", true), "HEALTHY");
        assert_eq!(super::system_component_status("database", false), "ERROR");
        assert_eq!(super::system_component_status("risk", true), "UNKNOWN");
    }

    #[test]
    fn enabled_venue_does_not_claim_degraded_or_connected_without_telemetry() {
        assert_eq!(super::venue_connection_status(true), "UNKNOWN");
        assert_eq!(super::venue_connection_status(false), "DISCONNECTED");
    }

    #[test]
    fn status_case_converts_snake_case_values() {
        assert_eq!(status_case("partially_filled"), "PartiallyFilled");
        assert_eq!(status_case("cancel_pending"), "CancelPending");
    }

    #[test]
    fn status_case_preserves_pascal_case_values() {
        assert_eq!(status_case("OrderFilled"), "OrderFilled");
    }
}
