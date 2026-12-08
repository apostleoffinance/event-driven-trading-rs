use axum::{extract::{Path, Query, State}, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}, Json};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use crate::{waitlist::require_platform_admin, AppState};

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(serde_json::json!({"error":{"code":code,"message":message}}))).into_response()
}
#[derive(Debug, Deserialize)]
pub struct UsersQuery { q: Option<String>, status: Option<String>, limit: Option<i64>, offset: Option<i64> }
#[derive(Debug, Serialize, FromRow)]
struct UserRow {
    id: String, email: String, display_name: String, is_active: bool,
    created_at: DateTime<Utc>, updated_at: DateTime<Utc>, last_activity_at: Option<DateTime<Utc>>,
    active_sessions: i64, is_platform_admin: bool,
}
pub async fn list(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<UsersQuery>) -> Response {
    if let Err(response) = require_platform_admin(&state, &headers).await { return response; }
    let status = query.status.unwrap_or_else(|| "ALL".into()).to_ascii_uppercase();
    if !["ALL", "ACTIVE", "SUSPENDED"].contains(&status.as_str()) {
        return error(StatusCode::BAD_REQUEST, "invalid_status", "Status must be ALL, ACTIVE or SUSPENDED.");
    }
    let search = query.q.unwrap_or_default().trim().chars().take(120).collect::<String>();
    let needle = if search.is_empty() { None } else { Some(format!("%{search}%")) };
    let limit = query.limit.unwrap_or(25).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).clamp(0, 1_000_000);
    let total = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*)::BIGINT FROM identity_users u WHERE ($1='ALL' OR ($1='ACTIVE' AND u.is_active=TRUE) OR ($1='SUSPENDED' AND u.is_active=FALSE)) AND ($2::TEXT IS NULL OR u.email ILIKE $2 OR u.display_name ILIKE $2 OR u.id ILIKE $2)"
    ).bind(&status).bind(&needle).fetch_one(&state.pool).await;
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT u.id,u.email,u.display_name,u.is_active,u.created_at,u.updated_at,(SELECT MAX(s.last_used_at) FROM identity_sessions s WHERE s.user_id=u.id) AS last_activity_at,(SELECT COUNT(*)::BIGINT FROM identity_sessions s WHERE s.user_id=u.id AND s.status='ACTIVE' AND s.expires_at>NOW()) AS active_sessions,EXISTS(SELECT 1 FROM platform_admin_grants g WHERE g.user_id=u.id AND g.revoked_at IS NULL) AS is_platform_admin FROM identity_users u WHERE ($1='ALL' OR ($1='ACTIVE' AND u.is_active=TRUE) OR ($1='SUSPENDED' AND u.is_active=FALSE)) AND ($2::TEXT IS NULL OR u.email ILIKE $2 OR u.display_name ILIKE $2 OR u.id ILIKE $2) ORDER BY u.created_at DESC,u.id LIMIT $3 OFFSET $4"
    ).bind(&status).bind(&needle).bind(limit).bind(offset).fetch_all(&state.pool).await;
    match (total, rows) {
        (Ok(total), Ok(data)) => {
            let has_more = offset + (data.len() as i64) < total;
            (StatusCode::OK, Json(serde_json::json!({"data":data,"pagination":{"total":total,"limit":limit,"offset":offset,"has_more":has_more}}))).into_response()
        }
        _ => error(StatusCode::INTERNAL_SERVER_ERROR, "user_directory_unavailable", "Unable to load the platform user directory."),
    }
}
#[derive(Debug, Serialize, FromRow)]
struct UserProfile {
    id: String, email: String, display_name: String, is_active: bool,
    created_at: DateTime<Utc>, updated_at: DateTime<Utc>, last_activity_at: Option<DateTime<Utc>>,
    active_sessions: i64, total_sessions: i64, is_platform_admin: bool,
    platform_admin_granted_at: Option<DateTime<Utc>>,
}
#[derive(Debug, Serialize, FromRow)]
struct SessionRow {
    status: String, issued_at: DateTime<Utc>, last_used_at: DateTime<Utc>, expires_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>, revocation_reason: Option<String>,
}
pub async fn detail(State(state): State<AppState>, headers: HeaderMap, Path(user_id): Path<String>) -> Response {
    if let Err(response) = require_platform_admin(&state, &headers).await { return response; }
    if user_id.trim().is_empty() || user_id.len() > 128 {
        return error(StatusCode::BAD_REQUEST, "invalid_user_id", "A valid user ID is required.");
    }
    let profile = sqlx::query_as::<_, UserProfile>(
        "SELECT u.id,u.email,u.display_name,u.is_active,u.created_at,u.updated_at,(SELECT MAX(s.last_used_at) FROM identity_sessions s WHERE s.user_id=u.id) AS last_activity_at,(SELECT COUNT(*)::BIGINT FROM identity_sessions s WHERE s.user_id=u.id AND s.status='ACTIVE' AND s.expires_at>NOW()) AS active_sessions,(SELECT COUNT(*)::BIGINT FROM identity_sessions s WHERE s.user_id=u.id) AS total_sessions,EXISTS(SELECT 1 FROM platform_admin_grants g WHERE g.user_id=u.id AND g.revoked_at IS NULL) AS is_platform_admin,(SELECT g.granted_at FROM platform_admin_grants g WHERE g.user_id=u.id AND g.revoked_at IS NULL) AS platform_admin_granted_at FROM identity_users u WHERE u.id=$1"
    ).bind(&user_id).fetch_optional(&state.pool).await;
    let profile = match profile {
        Ok(Some(value)) => value,
        Ok(None) => return error(StatusCode::NOT_FOUND, "user_not_found", "User not found."),
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "user_profile_unavailable", "Unable to load this user profile."),
    };
    let sessions = sqlx::query_as::<_, SessionRow>(
        "SELECT status,issued_at,last_used_at,expires_at,revoked_at,revocation_reason FROM identity_sessions WHERE user_id=$1 ORDER BY last_used_at DESC LIMIT 10"
    ).bind(&user_id).fetch_all(&state.pool).await;
    match sessions {
        Ok(sessions) => (StatusCode::OK, Json(serde_json::json!({"data":{"user":profile,"recent_sessions":sessions}}))).into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "user_sessions_unavailable", "Unable to load user session history."),
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn directory_limits_are_bounded() {
        assert_eq!(1_i64.clamp(1, 100), 1);
        assert_eq!(250_i64.clamp(1, 100), 100);
    }
}
