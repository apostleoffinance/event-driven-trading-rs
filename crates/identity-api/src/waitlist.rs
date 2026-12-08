use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use identity_token::AccessClaims;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::AppState;

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({
            "error": {
                "code": code,
                "message": message
            }
        })),
    )
        .into_response()
}

fn claims(state: &AppState, headers: &HeaderMap) -> Result<AccessClaims, Response> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or_else(|| {
            error(
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "Sign in to continue.",
            )
        })?;

    state.jwt.verify(token).map_err(|_| {
        error(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "A valid EdgeNest session is required.",
        )
    })
}

pub(crate) async fn require_platform_admin(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<String, Response> {
    let subject = claims(state, headers)?;
    let valid_session = persistence::TradingStore::new(state.pool.clone())
        .validate_access_token(&subject)
        .await
        .unwrap_or(false);

    if !valid_session {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            "session_invalid",
            "Your session is no longer valid.",
        ));
    }

    let active_admin = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM platform_admin_grants g JOIN identity_users u ON u.id=g.user_id WHERE g.user_id=$1 AND g.revoked_at IS NULL AND u.is_active=TRUE)",
    )
    .bind(&subject.sub)
    .fetch_one(&state.pool)
    .await;

    match active_admin {
        Ok(true) => Ok(subject.sub),
        Ok(false) => Err(error(
            StatusCode::FORBIDDEN,
            "platform_admin_required",
            "This area is restricted to EdgeNest platform administrators.",
        )),
        Err(_) => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            "Unable to verify platform permissions.",
        )),
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateApplication {
    full_name: String,
    email: String,
    phone: Option<String>,
    telegram_id: Option<String>,
    country: Option<String>,
    primary_market: Option<String>,
    referral_code: Option<String>,
    consent: bool,
}

fn clean_optional(value: Option<String>, max: usize) -> Result<Option<String>, ()> {
    match value {
        None => Ok(None),
        Some(value) => {
            let value = value.trim().to_owned();
            if value.is_empty() {
                Ok(None)
            } else if value.chars().count() <= max {
                Ok(Some(value))
            } else {
                Err(())
            }
        }
    }
}

pub async fn submit(
    State(state): State<AppState>,
    Json(input): Json<CreateApplication>,
) -> Response {
    let full_name = input.full_name.trim();
    if !input.consent {
        return error(
            StatusCode::BAD_REQUEST,
            "consent_required",
            "Consent is required to join the waitlist.",
        );
    }

    let email = input.email.trim().to_lowercase();
    let valid_email = email.len() <= 254
        && !email.chars().any(char::is_whitespace)
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
        });

    if full_name.is_empty() || full_name.chars().count() > 120 || !valid_email {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_application",
            "Enter a valid name and email address.",
        );
    }

    let phone = match clean_optional(input.phone, 32) {
        Ok(value) => value,
        Err(_) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_application",
                "Phone number is too long.",
            );
        }
    };
    let telegram_id = match clean_optional(input.telegram_id, 64) {
        Ok(value) => value,
        Err(_) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_application",
                "Telegram ID is too long.",
            );
        }
    };
    let country = match clean_optional(input.country, 100) {
        Ok(value) => value,
        Err(_) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_application",
                "Country is too long.",
            );
        }
    };
    let referral_code = match clean_optional(input.referral_code, 64) {
        Ok(value) => value,
        Err(_) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_application",
                "Referral code is too long.",
            );
        }
    };
    let primary_market = match clean_optional(input.primary_market, 32) {
        Ok(value) => value,
        Err(_) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_application",
                "Primary market is invalid.",
            );
        }
    };

    if primary_market.as_deref().is_some_and(|value| {
        !["Forex", "Crypto", "Commodities", "Indices", "Multi-market"].contains(&value)
    }) {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_application",
            "Select a supported primary market.",
        );
    }

    let result = sqlx::query(
        "INSERT INTO waitlist_applications(id,full_name,email,phone,telegram_id,country,primary_market,referral_code,consented_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8,NOW()) ON CONFLICT ((lower(email))) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(full_name)
    .bind(email)
    .bind(phone)
    .bind(telegram_id)
    .bind(country)
    .bind(primary_market)
    .bind(referral_code)
    .execute(&state.pool)
    .await;

    match result {
        Ok(_) => (
            StatusCode::ACCEPTED,
            Json(serde_json::json!({
                "data": { "accepted": true },
                "message": "Your application has been received."
            })),
        )
            .into_response(),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "waitlist_unavailable",
            "We couldn't save your application. Please try again.",
        ),
    }
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    status: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Debug, Serialize, FromRow)]
struct Application {
    id: Uuid,
    full_name: String,
    email: String,
    phone: Option<String>,
    telegram_id: Option<String>,
    country: Option<String>,
    primary_market: Option<String>,
    referral_code: Option<String>,
    status: String,
    created_at: chrono::DateTime<chrono::Utc>,
    reviewed_at: Option<chrono::DateTime<chrono::Utc>>,
    reviewed_by: Option<String>,
    decision_reason: Option<String>,
}

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Response {
    if let Err(response) = require_platform_admin(&state, &headers).await {
        return response;
    }

    let status = query
        .status
        .unwrap_or_else(|| "PENDING".into())
        .to_uppercase();
    if !["PENDING", "APPROVED", "REJECTED", "ALL"].contains(&status.as_str()) {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_status",
            "Status must be PENDING, APPROVED, REJECTED or ALL.",
        );
    }

    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);
    let rows = sqlx::query_as::<_, Application>(
        "SELECT id,full_name,email,phone,telegram_id,country,primary_market,referral_code,status,created_at,reviewed_at,reviewed_by,decision_reason FROM waitlist_applications WHERE ($1='ALL' OR status=$1) ORDER BY created_at DESC LIMIT $2 OFFSET $3",
    )
    .bind(status)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await;

    match rows {
        Ok(data) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "data": data,
                "pagination": {
                    "limit": limit,
                    "offset": offset
                }
            })),
        )
            .into_response(),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "waitlist_unavailable",
            "Unable to load waitlist applications.",
        ),
    }
}

#[derive(Debug, Deserialize)]
pub struct Decision {
    status: String,
    reason: Option<String>,
}

pub async fn decide(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(input): Json<Decision>,
) -> Response {
    let actor = match require_platform_admin(&state, &headers).await {
        Ok(value) => value,
        Err(response) => return response,
    };

    let status = input.status.trim().to_uppercase();
    if !["APPROVED", "REJECTED"].contains(&status.as_str()) {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_decision",
            "Decision must be APPROVED or REJECTED.",
        );
    }

    let reason = input
        .reason
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if reason
        .as_ref()
        .is_some_and(|value| value.chars().count() > 500)
    {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_reason",
            "Decision reason must be 500 characters or fewer.",
        );
    }

    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "Unable to process the decision.",
            );
        }
    };

    let previous = sqlx::query_scalar::<_, String>(
        "SELECT status FROM waitlist_applications WHERE id=$1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await;

    let previous = match previous {
        Ok(Some(value)) => value,
        Ok(None) => {
            let _ = tx.rollback().await;
            return error(
                StatusCode::NOT_FOUND,
                "application_not_found",
                "Application not found.",
            );
        }
        Err(_) => {
            let _ = tx.rollback().await;
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "Unable to load application.",
            );
        }
    };

    if previous != "PENDING" {
        let _ = tx.rollback().await;
        return error(
            StatusCode::CONFLICT,
            "application_already_reviewed",
            "This application has already been reviewed.",
        );
    }

    let event = if status == "APPROVED" {
        "APPLICATION_APPROVED"
    } else {
        "APPLICATION_REJECTED"
    };
    let update = sqlx::query(
        "UPDATE waitlist_applications SET status=$2,reviewed_at=NOW(),reviewed_by=$3,decision_reason=$4,updated_at=NOW() WHERE id=$1 AND status='PENDING'",
    )
    .bind(id)
    .bind(&status)
    .bind(&actor)
    .bind(&reason)
    .execute(&mut *tx)
    .await;

    if update.is_err() {
        let _ = tx.rollback().await;
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            "Unable to save the decision.",
        );
    }

    let audit = sqlx::query(
        "INSERT INTO waitlist_admin_events(application_id,actor_user_id,event_type,previous_status,new_status,reason) VALUES($1,$2,$3,$4,$5,$6)",
    )
    .bind(id)
    .bind(&actor)
    .bind(event)
    .bind(previous)
    .bind(&status)
    .bind(reason)
    .execute(&mut *tx)
    .await;

    if audit.is_err() || tx.commit().await.is_err() {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "decision_not_committed",
            "The decision could not be committed. No success was reported.",
        );
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "data": {
                "id": id,
                "status": status
            }
        })),
    )
        .into_response()
}
