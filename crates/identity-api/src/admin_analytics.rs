use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::{waitlist::require_platform_admin, AppState};

#[derive(Debug, Deserialize)]
pub struct OverviewQuery {
    days: Option<i64>,
}

#[derive(Debug, Serialize)]
struct Summary {
    total_users: i64,
    active_users: i64,
    new_users: i64,
    active_sessions: i64,
    platform_admins: i64,
    total_applications: i64,
    pending_applications: i64,
    approved_applications: i64,
    rejected_applications: i64,
}

#[derive(Debug, Serialize, FromRow)]
struct TrendPoint {
    date: String,
    registrations: i64,
}

pub async fn overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<OverviewQuery>,
) -> Response {
    if let Err(response) = require_platform_admin(&state, &headers).await {
        return response;
    }

    let days = query.days.unwrap_or(30).clamp(7, 90);

    let users = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT COUNT(*)::BIGINT, COUNT(*) FILTER (WHERE is_active)::BIGINT, COUNT(*) FILTER (WHERE created_at >= NOW() - ($1::BIGINT * INTERVAL '1 day'))::BIGINT FROM identity_users"
    )
    .bind(days)
    .fetch_one(&state.pool)
    .await;

    let sessions = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*)::BIGINT FROM identity_sessions WHERE status='ACTIVE' AND expires_at > NOW()"
    )
    .fetch_one(&state.pool)
    .await;

    let admins = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*)::BIGINT FROM platform_admin_grants g JOIN identity_users u ON u.id=g.user_id WHERE g.revoked_at IS NULL AND u.is_active=TRUE"
    )
    .fetch_one(&state.pool)
    .await;

    let waitlist = sqlx::query_as::<_, (i64, i64, i64, i64)>(
        "SELECT COUNT(*)::BIGINT, COUNT(*) FILTER (WHERE status='PENDING')::BIGINT, COUNT(*) FILTER (WHERE status='APPROVED')::BIGINT, COUNT(*) FILTER (WHERE status='REJECTED')::BIGINT FROM waitlist_applications"
    )
    .fetch_one(&state.pool)
    .await;

    let trend = sqlx::query_as::<_, TrendPoint>(
        "SELECT to_char(days.day, 'YYYY-MM-DD') AS date, COUNT(u.id)::BIGINT AS registrations FROM generate_series(date_trunc('day', NOW() - (($1::BIGINT - 1) * INTERVAL '1 day')), date_trunc('day', NOW()), INTERVAL '1 day') AS days(day) LEFT JOIN identity_users u ON u.created_at >= days.day AND u.created_at < days.day + INTERVAL '1 day' GROUP BY days.day ORDER BY days.day"
    )
    .bind(days)
    .fetch_all(&state.pool)
    .await;

    let ((total_users, active_users, new_users), active_sessions, platform_admins, (total_applications, pending_applications, approved_applications, rejected_applications), registration_trend) =
        match (users, sessions, admins, waitlist, trend) {
            (Ok(users), Ok(sessions), Ok(admins), Ok(waitlist), Ok(trend)) => (users, sessions, admins, waitlist, trend),
            _ => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({
                        "error": {
                            "code": "platform_overview_unavailable",
                            "message": "Unable to load platform overview metrics."
                        }
                    })),
                ).into_response();
            }
        };

    let summary = Summary {
        total_users,
        active_users,
        new_users,
        active_sessions,
        platform_admins,
        total_applications,
        pending_applications,
        approved_applications,
        rejected_applications,
    };

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "data": {
                "summary": summary,
                "registration_trend": registration_trend,
                "period_days": days,
                "generated_at": Utc::now()
            }
        })),
    ).into_response()
}

#[cfg(test)]
mod tests {
    #[test]
    fn overview_period_is_bounded_to_seven_through_ninety_days() {
        assert_eq!(0_i64.clamp(7, 90), 7);
        assert_eq!(30_i64.clamp(7, 90), 30);
        assert_eq!(365_i64.clamp(7, 90), 90);
    }
}
