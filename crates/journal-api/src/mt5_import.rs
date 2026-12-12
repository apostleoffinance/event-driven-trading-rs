//! Authenticated MT5 XLSX import: server-side preview, explicit confirmation,
//! owner-scoped persistence, and source-identity idempotency.
use axum::{
    body::Bytes,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, NaiveDateTime, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use trade_import_engine::{
    import_report, ExecutionKind, ImportPreview, Severity, TradeStatus, TradingPlatform,
    ValidationIssue, MAX_UPLOAD_BYTES,
};

use timezone_intelligence::{parse_local, OffsetSchedule, OffsetTransition, TimezoneError};

use crate::AppState;

const SOURCE_SYSTEM: &str = "mt5";
const PREVIEW_TTL_MINUTES: i64 = 30;

#[derive(Debug, Deserialize)]
pub struct PreviewQuery {
    pub journal_account_id: String,
    pub file_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ConfirmRequest {
    pub preview_id: String,
    /// Offset used before the first explicit transition.
    pub base_utc_offset_minutes: Option<i32>,
    /// Broker-confirmed effective local server timestamps and the offset
    /// applying from each transition onward (for DST/history changes).
    #[serde(default)]
    pub offset_transitions: Vec<OffsetTransition>,
    #[serde(default)]
    pub acknowledged_warning_codes: Vec<String>,
}

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(json!({"error":{"code":code,"message":message}}))).into_response()
}

fn source_time(raw: &str, schedule: &OffsetSchedule) -> Result<DateTime<Utc>, String> {
    schedule.resolve(raw).map(|resolved| resolved.utc).map_err(|error| match error {
        TimezoneError::AmbiguousLocalTime => format!("MT5 timestamp {raw} is ambiguous during a repeated server-clock interval."),
        TimezoneError::NonexistentLocalTime => format!("MT5 timestamp {raw} falls in a skipped server-clock interval."),
        other => format!("Could not resolve MT5 timestamp {raw}: {other}"),
    })
}

fn decimal_or_zero(value: Option<Decimal>) -> Decimal {
    value.unwrap_or(Decimal::ZERO)
}

fn trade_timestamp(value: &trade_import_engine::SourceTimestamp, schedule: &OffsetSchedule) -> Result<DateTime<Utc>, String> {
    source_time(&value.raw, schedule)
}

fn execution_timestamp(value: &trade_import_engine::SourceTimestamp, schedule: &OffsetSchedule) -> Result<DateTime<Utc>, String> {
    source_time(&value.raw, schedule)
}

fn preview_time_bounds(preview: &ImportPreview) -> Option<(NaiveDateTime, NaiveDateTime)> {
    let values = preview.trades.iter()
        .flat_map(|trade| {
            std::iter::once(trade.opened_at.raw.as_str())
                .chain(trade.closed_at.as_ref().map(|value| value.raw.as_str()))
        })
        .chain(preview.executions.iter().map(|execution| execution.executed_at.raw.as_str()))
        .filter_map(parse_local)
        .collect::<Vec<_>>();
    let start = values.iter().min().copied()?;
    let end = values.iter().max().copied()?;
    Some((start, end))
}

async fn schedule_for_iana_timezone(
    pool: &sqlx::PgPool,
    timezone: &str,
    preview: &ImportPreview,
) -> Result<OffsetSchedule, String> {
    let (start, end) = preview_time_bounds(preview)
        .ok_or_else(|| "The report does not contain usable source timestamps.".to_owned())?;
    let generated: sqlx::types::Json<Value> = sqlx::query_scalar(
        "SELECT build_broker_timezone_schedule($1,$2,$3)"
    )
    .bind(timezone)
    .bind(start)
    .bind(end)
    .fetch_one(pool)
    .await
    .map_err(|_| format!("Could not generate a historical timezone schedule for {timezone}."))?;
    let base = generated.0.get("base_utc_offset_minutes")
        .and_then(Value::as_i64)
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| "The generated broker timezone profile has no valid base offset.".to_owned())?;
    let transitions: Vec<OffsetTransition> = serde_json::from_value(
        generated.0.get("offset_transitions").cloned().unwrap_or_else(|| json!([]))
    ).map_err(|_| "The generated broker timezone transitions are malformed.".to_owned())?;
    let schedule = OffsetSchedule { base_utc_offset_minutes: base, transitions };
    schedule.validate().map_err(|value| value.to_string())?;
    Ok(schedule)
}

fn source_metadata(preview: &ImportPreview, schedule: &OffsetSchedule, profile_source: &str, fee_completeness: Value) -> Value {
    json!({
        "import_format":"xlsx",
        "source_file_sha256":preview.source_file_sha256,
        "source_file_name":preview.source_file_name,
        "report_profile":preview.report_profile,
        "normalizer_version":preview.normalizer_version,
        "source_account":preview.account,
        "server_time_offset_schedule":json!({"base_utc_offset_minutes":schedule.base_utc_offset_minutes,"offset_transitions":&schedule.transitions}),
        "timezone_profile_source":profile_source,
        "source_fee_completeness":fee_completeness
    })
}

/// Upload raw XLSX bytes. The account is explicitly selected by the signed-in
/// user; report account identity is shown in the preview and never auto-links.
pub async fn preview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PreviewQuery>,
    body: Bytes,
) -> Response {
    let claims = match state.auth.authenticate(&headers) {
        Ok(value) => value,
        Err(auth_error) => return auth_error.into_response(),
    };
    if query.journal_account_id.trim().is_empty() {
        return error(StatusCode::BAD_REQUEST, "journal_account_required", "Choose a Journal account.");
    }
    if body.is_empty() || body.len() > MAX_UPLOAD_BYTES {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "invalid_upload_size", "The XLSX upload must be between 1 byte and 10 MiB.");
    }
    let content_type = headers.get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok()).unwrap_or("");
    if !content_type.is_empty()
        && !content_type.contains("spreadsheetml")
        && !content_type.contains("octet-stream")
    {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_content_type", "Upload an XLSX workbook.");
    }
    let filename = query.file_name.as_deref()
        .map(|value| value.rsplit(|character| character == '/' || character == '\\').next().unwrap_or(value).trim())
        .filter(|value| !value.is_empty() && value.len() <= 180 && !value.chars().any(char::is_control))
        .unwrap_or("mt5-trade-history.xlsx");
    if !filename.to_ascii_lowercase().ends_with(".xlsx") {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "xlsx_required", "This endpoint accepts MT5 XLSX reports only.");
    }

    let account = sqlx::query(
        "SELECT currency, external_account_id FROM journal_accounts WHERE owner_id=$1 AND id=$2 AND archived=FALSE"
    )
    .bind(&claims.sub)
    .bind(&query.journal_account_id)
    .fetch_optional(state.store.pool()).await;
    let account = match account {
        Ok(Some(value)) => value,
        Ok(None) => return error(StatusCode::NOT_FOUND, "account_not_found", "Journal account not found."),
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", "Could not validate the Journal account."),
    };
    let journal_currency: String = account.get("currency");
    let external_account_id: Option<String> = account.get("external_account_id");

    let parsed = match import_report(&body, Some(filename)) {
        Ok(value) => value,
        Err(value) => return error(StatusCode::UNPROCESSABLE_ENTITY, "mt5_report_invalid", &value.to_string()),
    };
    if parsed.platform != TradingPlatform::Mt5 {
        return error(StatusCode::UNPROCESSABLE_ENTITY, "unsupported_report", "The workbook is not a supported MT5 Trade History report.");
    }
    if parsed.trades.is_empty() {
        return error(StatusCode::UNPROCESSABLE_ENTITY, "empty_report", "No MT5 positions were found in this report.");
    }
    if parsed.trades.len() > 10_000 || parsed.executions.len() > 20_000 {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "report_record_limit", "The report exceeds the supported trade or execution count.");
    }

    let mut preview = parsed;
    let mut account_warnings = Vec::new();
    if let (Some(report_id), Some(linked_id)) = (preview.account.account_number.as_deref(), external_account_id.as_deref()) {
        if report_id != linked_id {
            account_warnings.push(json!({
                "severity":"warning","code":"account_identity_mismatch",
                "message":"The MT5 account number differs from the Journal account's linked external account ID. Verify the destination before confirming."
            }));
        }
    } else {
        account_warnings.push(json!({
            "severity":"warning","code":"account_identity_unlinked",
            "message":"The report account number is not linked to this Journal account. The destination was selected manually."
        }));
    }
    if preview.account.currency.as_deref().is_some_and(|currency| currency != journal_currency) {
        account_warnings.push(json!({
            "severity":"warning","code":"account_currency_mismatch",
            "message":format!("The report currency ({}) differs from the Journal account currency ({}). No currency conversion will be performed.", preview.account.currency.as_deref().unwrap_or("unknown"), journal_currency)
        }));
    }

    for warning in &account_warnings {
        let code = warning.get("code").and_then(Value::as_str).unwrap_or("account_warning");
        let message = warning.get("message").and_then(Value::as_str).unwrap_or("Verify the selected Journal account.");
        preview.issues.push(ValidationIssue {
            severity: Severity::Warning,
            code: code.to_owned(),
            message: message.to_owned(),
            section: Some("Account".into()),
            row: None,
            source_id: preview.account.account_number.clone(),
        });
    }

    let timezone_profile = if let (Some(company), Some(server)) = (
        preview.account.company.as_deref().map(str::trim).filter(|v| !v.is_empty()),
        preview.account.broker_server.as_deref().map(str::trim).filter(|v| !v.is_empty()),
    ) {
        let broker_key = company.to_lowercase();
        let server_key = server.to_lowercase();
        let catalog = sqlx::query_as::<_, (String, i32, sqlx::types::Json<Value>, i32, Option<String>)>(
            r#"SELECT p.id,p.base_utc_offset_minutes,p.offset_transitions,p.profile_version,p.iana_timezone
               FROM broker_server_timezone_profiles p
               LEFT JOIN broker_server_timezone_profile_aliases a
                 ON a.profile_id=p.id AND a.platform=p.platform
                AND a.broker_key=$1 AND a.server_key=$2
               WHERE p.platform='mt5' AND p.verification_status='verified' AND p.active=TRUE
                 AND ((p.broker_key=$1 AND p.server_key=$2) OR a.id IS NOT NULL)
               ORDER BY p.profile_version DESC LIMIT 1"#
        ).bind(&broker_key).bind(&server_key).fetch_optional(state.store.pool()).await;
        match catalog {
            Ok(Some((id, base, transitions, version, timezone))) => {
                let schedule = if let Some(timezone) = timezone.as_deref() {
                    match schedule_for_iana_timezone(state.store.pool(), timezone, &preview).await {
                        Ok(value) => value,
                        Err(message) => return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_resolution_failed", &message),
                    }
                } else {
                    let parsed: Vec<OffsetTransition> = match serde_json::from_value(transitions.0) {
                        Ok(value) => value,
                        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_invalid", "The verified broker timezone profile is malformed."),
                    };
                    OffsetSchedule { base_utc_offset_minutes: base, transitions: parsed }
                };
                if let Err(message) = schedule.validate() {
                    return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_invalid", &message.to_string());
                }
                Some(json!({
                    "base_utc_offset_minutes":schedule.base_utc_offset_minutes,
                    "offset_transitions":schedule.transitions,
                    "profile_source":"catalog_verified",
                    "catalog_profile_id":id,
                    "catalog_profile_version":version,
                    "iana_timezone":timezone
                }))
            }
            Ok(None) => {
                match sqlx::query_as::<_, (i32, sqlx::types::Json<Value>, String)>(
                    "SELECT base_utc_offset_minutes,offset_transitions,profile_source FROM journal_account_timezone_profiles WHERE owner_id=$1 AND journal_account_id=$2 AND platform='mt5' AND broker_key=$3 AND server_key=$4"
                ).bind(&claims.sub).bind(&query.journal_account_id).bind(&broker_key).bind(&server_key).fetch_optional(state.store.pool()).await {
                    Ok(Some((base, transitions, source))) => Some(json!({
                        "base_utc_offset_minutes":base,
                        "offset_transitions":transitions.0,
                        "profile_source":source
                    })),
                    Ok(None) => None,
                    Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_lookup_failed", "Could not load the saved timezone profile."),
                }
            }
            Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_lookup_failed", "Could not load the broker timezone registry."),
        }
    } else { None };

    if timezone_profile.is_none() {
        if let (Some(company), Some(server)) = (
            preview.account.company.as_deref().map(str::trim).filter(|v| !v.is_empty()),
            preview.account.broker_server.as_deref().map(str::trim).filter(|v| !v.is_empty()),
        ) {
            let bounds = preview_time_bounds(&preview);
            let earliest = bounds.map(|value| value.0);
            let latest = bounds.map(|value| value.1);
            let _ = sqlx::query(
                r#"INSERT INTO broker_server_timezone_profile_candidates
                   (platform,broker_key,server_key,display_broker,display_server,earliest_source_time,latest_source_time)
                   VALUES('mt5',$1,$2,$3,$4,$5,$6)
                   ON CONFLICT(platform,broker_key,server_key) DO UPDATE SET
                     display_broker=EXCLUDED.display_broker,
                     display_server=EXCLUDED.display_server,
                     last_seen_at=NOW(),
                     report_count=broker_server_timezone_profile_candidates.report_count+1,
                     earliest_source_time=CASE
                       WHEN EXCLUDED.earliest_source_time IS NULL THEN broker_server_timezone_profile_candidates.earliest_source_time
                       WHEN broker_server_timezone_profile_candidates.earliest_source_time IS NULL THEN EXCLUDED.earliest_source_time
                       ELSE LEAST(broker_server_timezone_profile_candidates.earliest_source_time,EXCLUDED.earliest_source_time) END,
                     latest_source_time=CASE
                       WHEN EXCLUDED.latest_source_time IS NULL THEN broker_server_timezone_profile_candidates.latest_source_time
                       WHEN broker_server_timezone_profile_candidates.latest_source_time IS NULL THEN EXCLUDED.latest_source_time
                       ELSE GREATEST(broker_server_timezone_profile_candidates.latest_source_time,EXCLUDED.latest_source_time) END"#
            )
            .bind(company.to_lowercase()).bind(server.to_lowercase())
            .bind(company).bind(server).bind(earliest).bind(latest)
            .execute(state.store.pool()).await;
        }
    }

    // Opportunistic cleanup: keep completed audit records, but do not retain stale
    // unconfirmed payloads indefinitely.
    let _ = sqlx::query("DELETE FROM journal_import_previews WHERE status <> 'confirmed' AND expires_at < NOW() - INTERVAL '1 day'")
        .execute(state.store.pool()).await;

    let preview_id = uuid::Uuid::new_v4().to_string();
    let payload = match serde_json::to_value(&preview) {
        Ok(value) => value,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "preview_serialization_failed", "Could not stage the import preview."),
    };
    let inserted = sqlx::query(
        r#"INSERT INTO journal_import_previews
           (id,owner_id,journal_account_id,source_system,source_file_sha256,source_file_name,status,preview_payload,expires_at)
           VALUES($1,$2,$3,$4,$5,$6,'pending',$7,NOW()+($8::BIGINT * INTERVAL '1 minute'))"#
    )
    .bind(&preview_id)
    .bind(&claims.sub)
    .bind(&query.journal_account_id)
    .bind(SOURCE_SYSTEM)
    .bind(&preview.source_file_sha256)
    .bind(filename)
    .bind(sqlx::types::Json(payload))
    .bind(PREVIEW_TTL_MINUTES)
    .execute(state.store.pool()).await;
    if inserted.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "preview_stage_failed", "Could not stage the import preview.");
    }

    (StatusCode::OK, Json(json!({
        "data":{
            "preview_id":preview_id,
            "status":"pending_confirmation",
            "expires_in_minutes":PREVIEW_TTL_MINUTES,
            "journal_account":{"id":query.journal_account_id,"currency":journal_currency},
            "report":{
                "platform":"mt5","profile":preview.report_profile,
                "account":preview.account,"totals":preview.totals,
                "source_file_name":preview.source_file_name,
                "source_file_sha256":preview.source_file_sha256
            },
            "counts":{"trades":preview.trades.len(),"executions":preview.executions.len()},
            "trades":preview.trades,
            "executions":preview.executions,
            "issues":preview.issues,
            "account_warnings":account_warnings,
            "timezone_profile":timezone_profile
        }
    }))).into_response()
}

/// Confirm and persist the exact server-staged preview. Trade rows, source
/// records, executions, and batch accounting commit in one transaction.
pub async fn confirm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ConfirmRequest>,
) -> Response {
    let claims = match state.auth.authenticate(&headers) {
        Ok(value) => value,
        Err(auth_error) => return auth_error.into_response(),
    };
    if input.preview_id.trim().is_empty() {
        return error(StatusCode::BAD_REQUEST, "invalid_confirmation", "A preview ID is required.");
    }
    let mut tx = match state.store.pool().begin().await {
        Ok(value) => value,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", "Could not begin import transaction."),
    };
    let staged = sqlx::query(
        r#"SELECT journal_account_id,source_system,preview_payload,status,expires_at,import_batch_id
           FROM journal_import_previews
           WHERE id=$1 AND owner_id=$2
           FOR UPDATE"#
    )
    .bind(&input.preview_id)
    .bind(&claims.sub)
    .fetch_optional(&mut *tx).await;
    let staged = match staged {
        Ok(Some(value)) => value,
        Ok(None) => return error(StatusCode::NOT_FOUND, "preview_not_found", "Import preview not found."),
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", "Could not load import preview."),
    };
    let status: String = staged.get("status");
    let expires_at: DateTime<Utc> = staged.get("expires_at");
    // A client may lose the HTTP response after PostgreSQL commits. Replaying
    // the same confirmation must return the committed batch instead of making
    // a successful import look like a failure.
    if status == "confirmed" {
        let batch_id: Option<String> = staged.get("import_batch_id");
        let Some(batch_id) = batch_id else {
            return error(StatusCode::INTERNAL_SERVER_ERROR, "confirmed_batch_missing", "The confirmed import has no batch reference.");
        };
        let batch = sqlx::query_as::<_, (i64, i64, sqlx::types::Json<Value>)>(
            "SELECT imported_count,skipped_count,reconciliation FROM journal_import_batches WHERE owner_id=$1 AND id=$2 AND status='completed'"
        )
        .bind(&claims.sub)
        .bind(&batch_id)
        .fetch_optional(state.store.pool())
        .await;
        return match batch {
            Ok(Some((imported, skipped, reconciliation))) => {
                let value = &reconciliation.0;
                (StatusCode::OK, Json(json!({
                    "data": {
                        "batch_id": batch_id,
                        "status": "completed",
                        "trades": {
                            "imported": value.get("trades_imported").and_then(Value::as_i64).unwrap_or(0),
                            "skipped": value.get("trades_skipped").and_then(Value::as_i64).unwrap_or(0)
                        },
                        "executions": {
                            "imported": value.get("executions_imported").and_then(Value::as_i64).unwrap_or(0),
                            "skipped": value.get("executions_skipped").and_then(Value::as_i64).unwrap_or(0)
                        },
                        "source_file_sha256": value.get("source_file_sha256").cloned().unwrap_or(Value::Null),
                        "idempotent_replay": true,
                        "record_counts": {"imported": imported, "skipped": skipped}
                    }
                }))).into_response()
            }
            Ok(None) => error(StatusCode::CONFLICT, "confirmed_batch_unavailable", "The original import batch is not available for replay."),
            Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "batch_replay_lookup_failed", "Could not load the original import result.")
        };
    }
    if status != "pending" {
        return error(StatusCode::CONFLICT, "preview_already_used", "This import preview is no longer pending.");
    }
    if expires_at <= Utc::now() {
        let _ = sqlx::query("UPDATE journal_import_previews SET status='expired' WHERE id=$1 AND owner_id=$2")
            .bind(&input.preview_id).bind(&claims.sub).execute(&mut *tx).await;
        let _ = tx.commit().await;
        return error(StatusCode::GONE, "preview_expired", "The preview expired. Upload the report again.");
    }
    let journal_account_id: String = staged.get("journal_account_id");
    let source_system: String = staged.get("source_system");
    let payload: sqlx::types::Json<Value> = staged.get("preview_payload");
    let preview: ImportPreview = match serde_json::from_value(payload.0) {
        Ok(value) => value,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "preview_corrupt", "The staged preview could not be decoded."),
    };

    let broker_key = preview.account.company.as_deref().unwrap_or("").trim().to_lowercase();
    let server_key = preview.account.broker_server.as_deref().unwrap_or("").trim().to_lowercase();
    let mut profile_source = "user_confirmed".to_owned();
    let mut catalog_profile_id: Option<String> = None;
    let mut catalog_profile_version: Option<i32> = None;
    let schedule = if let Some(base_offset) = input.base_utc_offset_minutes {
        let value = OffsetSchedule { base_utc_offset_minutes: base_offset, transitions: input.offset_transitions.clone() };
        if let Err(message) = value.validate() {
            return error(StatusCode::BAD_REQUEST, "invalid_server_offset_schedule", &message.to_string());
        }
        value
    } else {
        if broker_key.is_empty() || server_key.is_empty() {
            return error(StatusCode::UNPROCESSABLE_ENTITY, "timezone_profile_unavailable", "The report does not identify an exact broker and MT5 server. A verified broker/server profile is required for automatic resolution.");
        }
        let catalog = sqlx::query_as::<_, (String, i32, sqlx::types::Json<Value>, i32, Option<String>)>(
            r#"SELECT p.id,p.base_utc_offset_minutes,p.offset_transitions,p.profile_version,p.iana_timezone
               FROM broker_server_timezone_profiles p
               LEFT JOIN broker_server_timezone_profile_aliases a
                 ON a.profile_id=p.id AND a.platform=p.platform
                AND a.broker_key=$1 AND a.server_key=$2
               WHERE p.platform='mt5' AND p.verification_status='verified' AND p.active=TRUE
                 AND ((p.broker_key=$1 AND p.server_key=$2) OR a.id IS NOT NULL)
               ORDER BY p.profile_version DESC LIMIT 1"#
        ).bind(&broker_key).bind(&server_key).fetch_optional(&mut *tx).await;
        match catalog {
            Ok(Some((id, base, transitions, version, timezone))) => {
                let value = if let Some(timezone) = timezone.as_deref() {
                    match schedule_for_iana_timezone(state.store.pool(), timezone, &preview).await {
                        Ok(value) => value,
                        Err(message) => return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_resolution_failed", &message),
                    }
                } else {
                    let parsed: Vec<OffsetTransition> = match serde_json::from_value(transitions.0) {
                        Ok(value) => value,
                        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_invalid", "The verified broker timezone profile is malformed."),
                    };
                    OffsetSchedule { base_utc_offset_minutes: base, transitions: parsed }
                };
                if let Err(message) = value.validate() {
                    return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_invalid", &message.to_string());
                }
                profile_source = "catalog_verified".into();
                catalog_profile_id = Some(id);
                catalog_profile_version = Some(version);
                value
            }
            Ok(None) => {
                let saved = sqlx::query_as::<_, (i32, sqlx::types::Json<Value>)>(
                    "SELECT base_utc_offset_minutes,offset_transitions FROM journal_account_timezone_profiles WHERE owner_id=$1 AND journal_account_id=$2 AND platform='mt5' AND broker_key=$3 AND server_key=$4"
                ).bind(&claims.sub).bind(&journal_account_id).bind(&broker_key).bind(&server_key).fetch_optional(&mut *tx).await;
                match saved {
                    Ok(Some((base, transitions))) => {
                        let parsed: Vec<OffsetTransition> = match serde_json::from_value(transitions.0) {
                            Ok(value) => value,
                            Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_invalid", "The saved account timezone profile is malformed."),
                        };
                        let value = OffsetSchedule { base_utc_offset_minutes: base, transitions: parsed };
                        if let Err(message) = value.validate() {
                            return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_invalid", &message.to_string());
                        }
                        profile_source = "user_confirmed".into();
                        value
                    }
                    Ok(None) => return error(StatusCode::UNPROCESSABLE_ENTITY, "timezone_profile_unavailable", "No verified historical timezone profile is available for this broker/server. Confirm a schedule once; EdgeNest will reuse it for this Journal account."),
                    Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_lookup_failed", "Could not load the saved timezone profile."),
                }
            }
            Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_lookup_failed", "Could not load the broker timezone registry."),
        }
    };

    if preview.issues.iter().any(|issue| issue.severity == Severity::Error) {
        return error(StatusCode::UNPROCESSABLE_ENTITY, "report_validation_failed", "The MT5 report contains blocking validation errors and cannot be imported.");
    }

    let mut required_acknowledgements = preview.issues.iter()
        .filter(|issue| issue.severity == Severity::Warning && issue.code != "server_timezone_unconfirmed")
        .map(|issue| issue.code.clone()).collect::<Vec<_>>();
    required_acknowledgements.sort();
    required_acknowledgements.dedup();
    let mut supplied = input.acknowledged_warning_codes.clone();
    supplied.sort();
    supplied.dedup();
    if required_acknowledgements.iter().any(|code| !supplied.contains(code)) {
        return error(StatusCode::UNPROCESSABLE_ENTITY, "warnings_not_acknowledged", "Review and acknowledge every validation warning before confirming the import.");
    }
    if preview.account.currency.as_deref().is_none() {
        return error(StatusCode::UNPROCESSABLE_ENTITY, "report_currency_missing", "The report does not identify an account currency; the import cannot safely assign P&L currency.");
    }
    if preview.trades.iter().any(|trade| trade.commission.is_none() || trade.swap.is_none() || trade.other_fees.is_none()) {
        return error(StatusCode::UNPROCESSABLE_ENTITY, "incomplete_position_fees", "At least one position is missing source commission, swap, or complete deal fees. Re-export the complete MT5 Trade History report; unknown fees will not be recorded as zero.");
    }
    if preview.trades.iter().any(|trade| trade.status == TradeStatus::Closed && (trade.closed_at.is_none() || trade.exit_price.is_none())) {
        return error(StatusCode::UNPROCESSABLE_ENTITY, "closed_position_incomplete", "A closed position is missing its close timestamp or exit price.");
    }

    // Lock the destination account again inside the transaction. The preview
    // cannot outlive account ownership or archive-state changes.
    let account_exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM journal_accounts WHERE owner_id=$1 AND id=$2 AND archived=FALSE)"
    ).bind(&claims.sub).bind(&journal_account_id).fetch_one(&mut *tx).await;
    if !matches!(account_exists, Ok(true)) {
        return error(StatusCode::NOT_FOUND, "account_not_found", "Journal account is no longer available.");
    }

    let batch_id = uuid::Uuid::new_v4().to_string();
    if sqlx::query("INSERT INTO journal_import_batches(id,owner_id,journal_account_id,source_system,status,source_record_count,metadata) VALUES($1,$2,$3,$4,'running',$5,$6)")
        .bind(&batch_id).bind(&claims.sub).bind(&journal_account_id).bind(&source_system)
        .bind((preview.trades.len()+preview.executions.len()) as i64)
        .bind(sqlx::types::Json(json!({"preview_id":input.preview_id,"source_file_sha256":preview.source_file_sha256,"source_file_name":preview.source_file_name,"report_profile":preview.report_profile,"source_account":preview.account,"source_report_totals":preview.totals})))
        .execute(&mut *tx).await.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "batch_create_failed", "Could not create the import batch.");
    }

    let mut trade_ids = std::collections::HashMap::<String,String>::new();
    let mut trades_imported = 0i64;
    let mut trades_skipped = 0i64;
    for trade in &preview.trades {
        let opened_at = match trade_timestamp(&trade.opened_at, &schedule) {
            Ok(value) => value,
            Err(message) => return error(StatusCode::UNPROCESSABLE_ENTITY, "timestamp_invalid", &message),
        };
        let closed_at = match trade.closed_at.as_ref().map(|value| trade_timestamp(value, &schedule)).transpose() {
            Ok(value) => value,
            Err(message) => return error(StatusCode::UNPROCESSABLE_ENTITY, "timestamp_invalid", &message),
        };
        if closed_at.as_ref().is_some_and(|closed| closed < &opened_at) {
            return error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_trade_lifecycle", "A converted close timestamp is earlier than its open timestamp. Verify the broker offset schedule.");
        }
        let fee_completeness = json!({
            "commission_known":trade.commission.is_some(),
            "swap_known":trade.swap.is_some(),
            "other_fees_known":trade.other_fees.is_some(),
            "net_pnl_known":trade.net_pnl.is_some()
        });
        let metadata = source_metadata(&preview, &schedule, &profile_source, fee_completeness);
        let trade_id = uuid::Uuid::new_v4().to_string();
        let direction = match trade.direction { trade_import_engine::Direction::Long => "long", trade_import_engine::Direction::Short => "short" };
        let status = match trade.status { TradeStatus::Open => "open", TradeStatus::Closed => "closed" };
        let inserted = sqlx::query(
            r#"INSERT INTO journal_trades
               (id,owner_id,journal_account_id,symbol,direction,status,source,source_system,source_trade_id,
                source_deal_ids,source_payload,opened_at,closed_at,quantity,entry_price,exit_price,stop_loss,
                take_profit,gross_pnl,commission,swap,other_fees,net_pnl,pnl_currency,raw_symbol,source_metadata)
               VALUES($1,$2,$3,$4,$5,$6,'mt5',$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25)
               ON CONFLICT (journal_account_id,source_system,source_trade_id)
                 WHERE source_system IS NOT NULL AND source_trade_id IS NOT NULL DO NOTHING
               RETURNING id"#
        )
        .bind(&trade_id).bind(&claims.sub).bind(&journal_account_id).bind(&trade.symbol)
        .bind(direction).bind(status).bind(&source_system).bind(&trade.source_trade_id)
        .bind(sqlx::types::Json(json!(trade.source_deal_ids)))
        .bind(sqlx::types::Json(&trade.source_payload))
        .bind(opened_at).bind(closed_at).bind(trade.quantity).bind(trade.entry_price)
        .bind(trade.exit_price).bind(trade.stop_loss).bind(trade.take_profit).bind(trade.gross_pnl)
        .bind(decimal_or_zero(trade.commission)).bind(decimal_or_zero(trade.swap))
        .bind(decimal_or_zero(trade.other_fees)).bind(trade.net_pnl)
        .bind(preview.account.currency.as_deref().unwrap_or("USD"))
        .bind(&trade.raw_symbol).bind(sqlx::types::Json(metadata))
        .fetch_optional(&mut *tx).await;
        let persisted_id = match inserted {
            Ok(Some(row)) => { trades_imported += 1; row.get::<String,_>("id") }
            Ok(None) => {
                trades_skipped += 1;
                match sqlx::query_scalar::<_,String>("SELECT id FROM journal_trades WHERE owner_id=$1 AND journal_account_id=$2 AND source_system=$3 AND source_trade_id=$4")
                    .bind(&claims.sub).bind(&journal_account_id).bind(&source_system).bind(&trade.source_trade_id)
                    .fetch_one(&mut *tx).await {
                    Ok(value)=>value,Err(_)=>return error(StatusCode::INTERNAL_SERVER_ERROR,"duplicate_lookup_failed","Could not resolve an existing source trade.")
                }
            }
            Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR,"trade_persist_failed","A trade could not be persisted; the transaction was not committed."),
        };
        trade_ids.insert(trade.source_position_id.clone(), persisted_id.clone());
        if sqlx::query(
            r#"INSERT INTO journal_trade_source_records
               (id,owner_id,journal_account_id,trade_id,import_batch_id,source_system,source_record_id,
                source_position_id,raw_symbol,source_opened_at,source_closed_at,source_payload)
               VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)
               ON CONFLICT (journal_account_id,source_system,source_record_id) DO NOTHING"#
        )
        .bind(uuid::Uuid::new_v4().to_string()).bind(&claims.sub).bind(&journal_account_id)
        .bind(&persisted_id).bind(&batch_id).bind(&source_system).bind(&trade.source_trade_id)
        .bind(&trade.source_position_id).bind(&trade.raw_symbol).bind(opened_at).bind(closed_at)
        .bind(sqlx::types::Json(&trade.source_payload)).execute(&mut *tx).await.is_err() {
            return error(StatusCode::INTERNAL_SERVER_ERROR,"source_record_persist_failed","A source provenance record could not be persisted.");
        }
    }

    let mut executions_imported = 0i64;
    let mut executions_skipped = 0i64;
    for execution in &preview.executions {
        let executed_at = match execution_timestamp(&execution.executed_at, &schedule) {
            Ok(value) => value,
            Err(message) => return error(StatusCode::UNPROCESSABLE_ENTITY, "timestamp_invalid", &message),
        };
        let trade_id = execution.source_position_id.as_ref().and_then(|id| trade_ids.get(id)).cloned();
        let execution_type = match execution.kind { ExecutionKind::Entry => "entry", ExecutionKind::Exit => "exit" };
        let side = match execution.side { trade_import_engine::Direction::Long => "buy", trade_import_engine::Direction::Short => "sell" };
        let execution_metadata = json!({
            "import_profile":preview.report_profile,
            "source_file_sha256":preview.source_file_sha256,
            "normalizer_version":preview.normalizer_version,
            "source_fee_fields_known":{
                "commission":execution.commission.is_some(),
                "swap":execution.swap.is_some(),
                "fee":execution.fee.is_some(),
                "realized_pnl":execution.realized_pnl.is_some()
            },
            "source_payload":execution.source_payload
        });
        let result = sqlx::query(
            r#"INSERT INTO journal_trade_executions
               (id,owner_id,journal_account_id,trade_id,source_system,source_execution_id,
                source_position_id,source_deal_id,raw_symbol,execution_type,side,executed_at,
                quantity,price,commission,swap,other_fees,realized_pnl,metadata,source_metadata)
               VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20)
               ON CONFLICT (owner_id,journal_account_id,source_system,source_execution_id)
                 WHERE source_system IS NOT NULL AND source_execution_id IS NOT NULL DO NOTHING"#
        )
        .bind(uuid::Uuid::new_v4().to_string()).bind(&claims.sub).bind(&journal_account_id)
        .bind(trade_id).bind(&source_system).bind(&execution.source_execution_id)
        .bind(&execution.source_position_id).bind(&execution.source_deal_id)
        .bind(&execution.symbol).bind(execution_type).bind(side).bind(executed_at)
        .bind(execution.quantity).bind(execution.price).bind(decimal_or_zero(execution.commission))
        .bind(decimal_or_zero(execution.swap)).bind(decimal_or_zero(execution.fee))
        .bind(execution.realized_pnl).bind(sqlx::types::Json(&execution_metadata))
        .bind(sqlx::types::Json(json!({"source_file_sha256":preview.source_file_sha256,"report_profile":preview.report_profile})))
        .execute(&mut *tx).await;
        match result {
            Ok(value) if value.rows_affected()==1 => executions_imported+=1,
            Ok(_) => executions_skipped+=1,
            Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR,"execution_persist_failed","An execution could not be persisted; the transaction was not committed."),
        }
    }

    if !broker_key.is_empty() && !server_key.is_empty() {
        let transitions = serde_json::to_value(&schedule.transitions).unwrap_or_else(|_| json!([]));
        if sqlx::query(
            r#"INSERT INTO journal_account_timezone_profiles
               (owner_id,journal_account_id,platform,broker_key,server_key,broker_display,server_display,
                base_utc_offset_minutes,offset_transitions,profile_source,catalog_profile_id,catalog_profile_version,
                evidence_reference,confirmed_at,updated_at)
               VALUES($1,$2,'mt5',$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,NOW(),NOW())
               ON CONFLICT(owner_id,journal_account_id,platform,broker_key,server_key)
               DO UPDATE SET broker_display=EXCLUDED.broker_display,server_display=EXCLUDED.server_display,
                 base_utc_offset_minutes=EXCLUDED.base_utc_offset_minutes,offset_transitions=EXCLUDED.offset_transitions,
                 profile_source=EXCLUDED.profile_source,catalog_profile_id=EXCLUDED.catalog_profile_id,
                 catalog_profile_version=EXCLUDED.catalog_profile_version,evidence_reference=EXCLUDED.evidence_reference,
                 confirmed_at=NOW(),updated_at=NOW()"#
        )
        .bind(&claims.sub).bind(&journal_account_id).bind(&broker_key).bind(&server_key)
        .bind(&preview.account.company).bind(&preview.account.broker_server)
        .bind(schedule.base_utc_offset_minutes).bind(sqlx::types::Json(transitions))
        .bind(&profile_source).bind(&catalog_profile_id).bind(catalog_profile_version)
        .bind(Option::<String>::None).execute(&mut *tx).await.is_err() {
            return error(StatusCode::INTERNAL_SERVER_ERROR, "timezone_profile_persist_failed", "The timezone profile could not be saved; the import was not committed.");
        }
    }

    if sqlx::query(
        "UPDATE journal_import_batches SET status='completed',imported_count=$2,skipped_count=$3,failed_count=0,completed_at=$4,reconciliation=$5 WHERE owner_id=$1 AND id=$6"
    )
    .bind(&claims.sub).bind(trades_imported+executions_imported)
    .bind(trades_skipped+executions_skipped).bind(Utc::now())
    .bind(sqlx::types::Json(json!({
        "trades_imported":trades_imported,"trades_skipped":trades_skipped,
        "executions_imported":executions_imported,"executions_skipped":executions_skipped,
        "source_file_sha256":preview.source_file_sha256
    })))
    .bind(&batch_id).execute(&mut *tx).await.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR,"batch_finalize_failed","Could not finalize the import batch.");
    }
    if sqlx::query("UPDATE journal_import_previews SET status='confirmed',confirmed_at=NOW(),import_batch_id=$3 WHERE id=$1 AND owner_id=$2")
        .bind(&input.preview_id).bind(&claims.sub).bind(&batch_id).execute(&mut *tx).await.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR,"preview_finalize_failed","Could not finalize the preview.");
    }
    if tx.commit().await.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR,"import_commit_failed","The import transaction could not be committed.");
    }
    (StatusCode::CREATED, Json(json!({
        "data":{
            "batch_id":batch_id,"status":"completed",
            "trades":{"imported":trades_imported,"skipped":trades_skipped},
            "executions":{"imported":executions_imported,"skipped":executions_skipped},
            "source_file_sha256":preview.source_file_sha256
        }
    }))).into_response()
}


#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(base: i32, effective_at: &str, next: i32) -> OffsetSchedule {
        OffsetSchedule {
            base_utc_offset_minutes: base,
            transitions: vec![OffsetTransition {
                effective_at: effective_at.into(),
                offset_minutes: next,
            }],
        }
    }

    #[test]
    fn fixed_tentrade_utc_plus_three_schedule_resolves_without_dst_transitions() {
        let schedule = OffsetSchedule {
            base_utc_offset_minutes: 180,
            transitions: Vec::new(),
        };
        let resolved = source_time("2026.12.12 12:34:56", &schedule).unwrap();
        assert_eq!(resolved.to_rfc3339(), "2026-12-12T09:34:56+00:00");
        assert_eq!(schedule.transitions.len(), 0);
    }

    #[test]
    fn offset_schedule_applies_historical_transition() {
        let schedule = schedule(180, "2026-10-25 03:00:00", 120);
        let before = source_time("2026.10.24 12:00:00", &schedule).unwrap();
        let after = source_time("2026.11.04 12:00:00", &schedule).unwrap();
        assert_eq!(before.to_rfc3339(), "2026-10-24T09:00:00+00:00");
        assert_eq!(after.to_rfc3339(), "2026-11-04T10:00:00+00:00");
    }

    #[test]
    fn offset_schedule_rejects_repeated_dst_hour() {
        let schedule = schedule(180, "2026-10-25 03:00:00", 120);
        assert!(source_time("2026.10.25 02:30:00", &schedule).is_err());
    }

    #[test]
    fn offset_schedule_rejects_nonexistent_dst_hour() {
        let schedule = schedule(120, "2026-03-29 02:00:00", 180);
        assert!(source_time("2026.03.29 02:30:00", &schedule).is_err());
    }

    #[test]
    fn offset_schedule_requires_ordered_transitions() {
        let schedule = OffsetSchedule {
            base_utc_offset_minutes: 180,
            transitions: vec![
                OffsetTransition { effective_at:"2026-10-25 03:00:00".into(), offset_minutes:120 },
                OffsetTransition { effective_at:"2026-03-29 02:00:00".into(), offset_minutes:180 },
            ],
        };
        assert_eq!(schedule.validate(), Err(TimezoneError::TransitionsNotOrdered));
    }
}
