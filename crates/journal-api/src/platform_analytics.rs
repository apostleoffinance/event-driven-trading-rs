//! Platform-wide, read-only product adoption analytics.
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ProductAnalyticsQuery {
    days: Option<i64>,
}

#[derive(Debug, Serialize)]
struct ProductSummary {
    journal_accounts: i64,
    active_journal_accounts: i64,
    journal_users: i64,
    total_trades: i64,
    closed_trades: i64,
    active_traders: i64,
    organizations: i64,
    active_workspaces: i64,
    import_batches: i64,
    screenshots: i64,
}

#[derive(Debug, Serialize, FromRow)]
struct TrendPoint {
    date: String,
    trades_created: i64,
    active_traders: i64,
}

#[derive(Debug, Serialize, FromRow)]
struct Breakdown {
    label: String,
    count: i64,
}

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(serde_json::json!({"error":{"code":code,"message":message}}))).into_response()
}

pub async fn overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProductAnalyticsQuery>,
) -> Response {
    let claims = match state.auth.authenticate(&headers) {
        Ok(value) => value,
        Err(error) => return error.into_response(),
    };
    let active_admin = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM platform_admin_grants g JOIN identity_users u ON u.id=g.user_id WHERE g.user_id=$1 AND g.revoked_at IS NULL AND u.is_active=TRUE)",
    )
    .bind(&claims.sub)
    .fetch_one(state.store.pool())
    .await;
    match active_admin {
        Ok(true) => {}
        Ok(false) => return error(StatusCode::FORBIDDEN, "platform_admin_required", "This area is restricted to EdgeNest platform administrators."),
        Err(_) => return error(StatusCode::SERVICE_UNAVAILABLE, "platform_admin_check_unavailable", "Unable to verify platform permissions."),
    }

    let days = query.days.unwrap_or(30).clamp(7, 90);
    let summary = sqlx::query_as::<_, (i64,i64,i64,i64,i64,i64,i64,i64,i64,i64)>(
        r#"
        SELECT
          (SELECT COUNT(*) FROM journal_accounts)::BIGINT,
          (SELECT COUNT(*) FROM journal_accounts WHERE archived=FALSE)::BIGINT,
          (SELECT COUNT(DISTINCT owner_id) FROM journal_accounts WHERE archived=FALSE)::BIGINT,
          (SELECT COUNT(*) FROM journal_trades)::BIGINT,
          (SELECT COUNT(*) FROM journal_trades WHERE status='closed')::BIGINT,
          (SELECT COUNT(DISTINCT owner_id) FROM journal_trades WHERE opened_at >= NOW() - ($1::BIGINT * INTERVAL '1 day'))::BIGINT,
          (SELECT COUNT(*) FROM organizations WHERE status='ACTIVE')::BIGINT,
          (SELECT COUNT(*) FROM workspaces WHERE status='ACTIVE')::BIGINT,
          (SELECT COUNT(*) FROM journal_import_batches)::BIGINT,
          (SELECT COUNT(*) FROM journal_screenshots)::BIGINT
        "#,
    )
    .bind(days)
    .fetch_one(state.store.pool())
    .await;
    let (journal_accounts,active_journal_accounts,journal_users,total_trades,closed_trades,active_traders,organizations,active_workspaces,import_batches,screenshots) = match summary {
        Ok(row) => row,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "product_analytics_unavailable", "Unable to load product adoption metrics."),
    };

    let trend = sqlx::query_as::<_, TrendPoint>(
        r#"
        SELECT to_char(d.day,'YYYY-MM-DD') AS date,
          created.trades_created,
          active.active_traders
        FROM generate_series(
          date_trunc('day',NOW() - (($1::BIGINT - 1) * INTERVAL '1 day')),
          date_trunc('day',NOW()), INTERVAL '1 day'
        ) AS d(day)
        LEFT JOIN LATERAL (
          SELECT COUNT(*)::BIGINT AS trades_created
          FROM journal_trades t
          WHERE t.created_at >= d.day AND t.created_at < d.day + INTERVAL '1 day'
        ) created ON TRUE
        LEFT JOIN LATERAL (
          SELECT COUNT(DISTINCT t.owner_id)::BIGINT AS active_traders
          FROM journal_trades t
          WHERE t.opened_at >= d.day AND t.opened_at < d.day + INTERVAL '1 day'
        ) active ON TRUE
        ORDER BY d.day
        "#,
    )
    .bind(days)
    .fetch_all(state.store.pool())
    .await;
    let trade_sources = sqlx::query_as::<_, Breakdown>(
        "SELECT source AS label, COUNT(*)::BIGINT AS count FROM journal_trades GROUP BY source ORDER BY count DESC, label",
    ).fetch_all(state.store.pool()).await;
    let asset_classes = sqlx::query_as::<_, Breakdown>(
        "SELECT asset_class AS label, COUNT(*)::BIGINT AS count FROM journal_trades GROUP BY asset_class ORDER BY count DESC, label",
    ).fetch_all(state.store.pool()).await;
    let account_types = sqlx::query_as::<_, Breakdown>(
        "SELECT account_type AS label, COUNT(*)::BIGINT AS count FROM journal_accounts WHERE archived=FALSE GROUP BY account_type ORDER BY count DESC, label",
    ).fetch_all(state.store.pool()).await;
    let (trend,trade_sources,asset_classes,account_types) = match (trend,trade_sources,asset_classes,account_types) {
        (Ok(a),Ok(b),Ok(c),Ok(d)) => (a,b,c,d),
        _ => return error(StatusCode::INTERNAL_SERVER_ERROR, "product_analytics_unavailable", "Unable to load product usage breakdowns."),
    };

    Json(serde_json::json!({
        "data": {
            "summary": ProductSummary {
                journal_accounts, active_journal_accounts, journal_users, total_trades,
                closed_trades, active_traders, organizations, active_workspaces,
                import_batches, screenshots
            },
            "trade_trend": trend,
            "trade_sources": trade_sources,
            "asset_classes": asset_classes,
            "account_types": account_types,
            "period_days": days,
            "generated_at": Utc::now(),
            "definitions": {
                "active_traders": format!("Distinct Journal owners with a trade opened in the last {days} days."),
                "journal_users": "Distinct owners with at least one non-archived Journal account.",
                "trade_counts": "Journal records only; these are not OMS orders, fills or positions.",
                "financial_values": "No trader-level P&L, balances or personal trading records are exposed in this platform aggregate."
            }
        }
    })).into_response()
}

#[cfg(test)]
mod tests {
    #[test]
    fn product_analytics_period_is_bounded() {
        assert_eq!(0_i64.clamp(7,90),7);
        assert_eq!(30_i64.clamp(7,90),30);
        assert_eq!(365_i64.clamp(7,90),90);
    }
}
