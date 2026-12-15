use std::time::Duration;

use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::timeout::TimeoutLayer;

use crate::analytics::{
    compute_summary, compute_timeline, spans_to_csv, SummaryResponse, TimelineEntry,
};
use crate::error::ApiError;
use crate::pipeline::SharedDaemonStatus;
use crate::rules::{
    CategorizationRule, Category, MatchField, MatchType, NewCategorizationRule, NewCategory,
    NewPrivacyRule, PrivacyAction, PrivacyRule,
};
use crate::storage::{ActivitySpan, ManualEntry, SpanQuery, Storage};

/// Shared application state for Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pub storage: Storage,
    pub status: SharedDaemonStatus,
    pub api_token: String,
    pub started_at: i64,
}

/// Builds the `/api/v1` router with bearer-token auth and strict CORS.
pub fn build_router(state: AppState, allowed_origins: &[String]) -> Router {
    let cors = build_cors_layer(allowed_origins);

    let protected = Router::new()
        .route("/api/v1/status", get(get_status))
        .route("/api/v1/summary", get(get_summary))
        .route("/api/v1/timeline", get(get_timeline))
        .route("/api/v1/events", get(get_events))
        .route(
            "/api/v1/categories",
            get(list_categories).post(create_category),
        )
        .route(
            "/api/v1/categories/{id}",
            put(update_category).delete(delete_category),
        )
        .route("/api/v1/rules", get(list_rules).post(create_rule))
        .route("/api/v1/rules/{id}", put(update_rule).delete(delete_rule))
        .route("/api/v1/timer", get(get_timer))
        .route("/api/v1/timer/start", post(start_timer))
        .route("/api/v1/timer/stop", post(stop_timer))
        .route("/api/v1/timer/entries", post(create_manual_entry))
        .route(
            "/api/v1/timer/entries/{id}",
            put(update_manual_entry).delete(delete_manual_entry),
        )
        .route("/api/v1/export", get(export_data))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_bearer_auth,
        ));

    Router::new()
        .route("/api/v1/health", get(get_health))
        .merge(protected)
        .layer(cors)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(15),
        ))
        .with_state(state)
}

fn build_cors_layer(allowed_origins: &[String]) -> CorsLayer {
    let parsed: Vec<HeaderValue> = allowed_origins
        .iter()
        .filter_map(|origin| HeaderValue::from_str(origin).ok())
        .collect();

    CorsLayer::new()
        .allow_origin(AllowOrigin::list(parsed))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
}

async fn require_bearer_auth(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let auth_header = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or(ApiError::Unauthorized)?;

    let provided = auth_header
        .strip_prefix("Bearer ")
        .ok_or(ApiError::Unauthorized)?;

    if !constant_time_eq(provided.as_bytes(), state.api_token.as_bytes()) {
        return Err(ApiError::Unauthorized);
    }

    Ok(next.run(req).await)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
    schema_version: i64,
}

async fn get_health(State(state): State<AppState>) -> Result<Json<HealthResponse>, ApiError> {
    let schema_version = state.storage.schema_version()?;
    Ok(Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        schema_version,
    }))
}

#[derive(Serialize)]
struct StatusResponse {
    tracking: bool,
    is_afk: bool,
    is_screen_locked: bool,
    accessibility_granted: bool,
    last_sample_ts: Option<i64>,
    current_app_name: Option<String>,
    uptime_secs: i64,
}

async fn get_status(State(state): State<AppState>) -> Json<StatusResponse> {
    let runtime = state.status.read().await.clone();
    let now = chrono::Utc::now().timestamp();
    Json(StatusResponse {
        tracking: runtime.tracking,
        is_afk: runtime.is_afk,
        is_screen_locked: runtime.is_screen_locked,
        accessibility_granted: runtime.accessibility_granted,
        last_sample_ts: runtime.last_sample_ts,
        current_app_name: runtime.current_app_name,
        uptime_secs: (now - state.started_at).max(0),
    })
}

#[derive(Deserialize)]
struct RangeQuery {
    from: Option<i64>,
    to: Option<i64>,
    #[serde(default)]
    include_afk: bool,
    limit: Option<usize>,
    offset: Option<usize>,
}

async fn get_summary(
    State(state): State<AppState>,
    Query(q): Query<RangeQuery>,
) -> Result<Json<SummaryResponse>, ApiError> {
    let summary = compute_summary(&state.storage, q.from, q.to, q.include_afk)?;
    Ok(Json(summary))
}

async fn get_timeline(
    State(state): State<AppState>,
    Query(q): Query<RangeQuery>,
) -> Result<Json<Vec<TimelineEntry>>, ApiError> {
    let entries = compute_timeline(
        &state.storage,
        &SpanQuery {
            from: q.from,
            to: q.to,
            include_afk: q.include_afk,
            limit: q.limit.or(Some(500)),
            offset: q.offset,
            descending: true,
        },
    )?;
    Ok(Json(entries))
}

async fn get_events(
    State(state): State<AppState>,
    Query(q): Query<RangeQuery>,
) -> Result<Json<Vec<ActivitySpan>>, ApiError> {
    let spans = state.storage.query_spans(&SpanQuery {
        from: q.from,
        to: q.to,
        include_afk: q.include_afk,
        limit: q.limit.or(Some(1000)),
        offset: q.offset,
        descending: false,
    })?;
    Ok(Json(spans))
}

async fn list_categories(State(state): State<AppState>) -> Result<Json<Vec<Category>>, ApiError> {
    Ok(Json(state.storage.list_categories()?))
}

async fn create_category(
    State(state): State<AppState>,
    Json(payload): Json<NewCategory>,
) -> Result<(StatusCode, Json<Category>), ApiError> {
    let created = state.storage.create_category(&payload)?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_category(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<NewCategory>,
) -> Result<Json<Category>, ApiError> {
    let updated = state.storage.update_category(id, &payload)?;
    Ok(Json(updated))
}

async fn delete_category(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    state.storage.delete_category(id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
struct RulesListResponse {
    categorization_rules: Vec<CategorizationRule>,
    privacy_rules: Vec<PrivacyRule>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum RulePayload {
    Categorization(NewCategorizationRule),
    Privacy(NewPrivacyRule),
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum RuleResponse {
    Categorization(CategorizationRule),
    Privacy(PrivacyRule),
}

async fn list_rules(State(state): State<AppState>) -> Result<Json<RulesListResponse>, ApiError> {
    let categorization_rules = state.storage.list_categorization_rules()?;
    let privacy_rules = state.storage.list_privacy_rules()?;
    Ok(Json(RulesListResponse {
        categorization_rules,
        privacy_rules,
    }))
}

async fn create_rule(
    State(state): State<AppState>,
    Json(payload): Json<RulePayload>,
) -> Result<(StatusCode, Json<RuleResponse>), ApiError> {
    match payload {
        RulePayload::Categorization(input) => {
            let rule = state.storage.create_categorization_rule(&input)?;
            Ok((
                StatusCode::CREATED,
                Json(RuleResponse::Categorization(rule)),
            ))
        }
        RulePayload::Privacy(input) => {
            let rule = state.storage.create_privacy_rule(&input)?;
            Ok((StatusCode::CREATED, Json(RuleResponse::Privacy(rule))))
        }
    }
}

#[derive(Deserialize)]
struct RuleKindQuery {
    kind: Option<String>,
}

async fn update_rule(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<RulePayload>,
) -> Result<Json<RuleResponse>, ApiError> {
    match payload {
        RulePayload::Categorization(input) => {
            let rule = state.storage.update_categorization_rule(id, &input)?;
            Ok(Json(RuleResponse::Categorization(rule)))
        }
        RulePayload::Privacy(input) => {
            let rule = state.storage.update_privacy_rule(id, &input)?;
            Ok(Json(RuleResponse::Privacy(rule)))
        }
    }
}

async fn delete_rule(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<RuleKindQuery>,
) -> Result<StatusCode, ApiError> {
    match q.kind.as_deref().unwrap_or("categorization") {
        "categorization" => state.storage.delete_categorization_rule(id)?,
        "privacy" => state.storage.delete_privacy_rule(id)?,
        other => {
            return Err(ApiError::BadRequest(format!(
                "invalid rule kind '{other}', expected 'categorization' or 'privacy'"
            )));
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct TimerQuery {
    from: Option<i64>,
    to: Option<i64>,
    limit: Option<usize>,
}

#[derive(Serialize)]
struct TimerListResponse {
    active: Option<ManualEntry>,
    entries: Vec<ManualEntry>,
}

#[derive(Deserialize)]
struct StartTimerPayload {
    #[serde(default)]
    description: String,
    category_id: Option<i64>,
}

#[derive(Serialize)]
struct StopTimerResponse {
    stopped: Option<ManualEntry>,
}

#[derive(Deserialize)]
struct CreateManualEntryPayload {
    #[serde(default)]
    description: String,
    category_id: Option<i64>,
    start_ts: i64,
    end_ts: i64,
}

#[derive(Deserialize)]
struct UpdateManualEntryPayload {
    #[serde(default)]
    description: String,
    category_id: Option<i64>,
    start_ts: Option<i64>,
    end_ts: Option<i64>,
}

async fn get_timer(
    State(state): State<AppState>,
    Query(q): Query<TimerQuery>,
) -> Result<Json<TimerListResponse>, ApiError> {
    let now = chrono::Utc::now().timestamp();
    let active = state.storage.get_active_manual_entry(now)?;
    let entries = state
        .storage
        .list_manual_entries(q.from, q.to, q.limit.or(Some(100)), now)?;
    Ok(Json(TimerListResponse { active, entries }))
}

async fn start_timer(
    State(state): State<AppState>,
    Json(payload): Json<StartTimerPayload>,
) -> Result<(StatusCode, Json<ManualEntry>), ApiError> {
    let now = chrono::Utc::now().timestamp();
    let entry = state
        .storage
        .start_manual_timer(&payload.description, payload.category_id, now)?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn stop_timer(State(state): State<AppState>) -> Result<Json<StopTimerResponse>, ApiError> {
    let now = chrono::Utc::now().timestamp();
    let stopped = state.storage.stop_manual_timer(now)?;
    Ok(Json(StopTimerResponse { stopped }))
}

async fn create_manual_entry(
    State(state): State<AppState>,
    Json(payload): Json<CreateManualEntryPayload>,
) -> Result<(StatusCode, Json<ManualEntry>), ApiError> {
    let now = chrono::Utc::now().timestamp();
    let entry = state.storage.create_manual_entry(
        &payload.description,
        payload.category_id,
        payload.start_ts,
        payload.end_ts,
        now,
    )?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn update_manual_entry(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateManualEntryPayload>,
) -> Result<Json<ManualEntry>, ApiError> {
    let now = chrono::Utc::now().timestamp();
    let entry = state.storage.update_manual_entry(
        id,
        &payload.description,
        payload.category_id,
        payload.start_ts,
        payload.end_ts,
        now,
    )?;
    Ok(Json(entry))
}

async fn delete_manual_entry(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    state.storage.delete_manual_entry(id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ExportQuery {
    #[serde(default = "default_export_format")]
    format: String,
    from: Option<i64>,
    to: Option<i64>,
    #[serde(default)]
    include_afk: bool,
}

fn default_export_format() -> String {
    "json".to_string()
}

async fn export_data(
    State(state): State<AppState>,
    Query(q): Query<ExportQuery>,
) -> Result<Response, ApiError> {
    let spans = state.storage.query_spans(&SpanQuery {
        from: q.from,
        to: q.to,
        include_afk: q.include_afk,
        limit: None,
        offset: None,
        descending: false,
    })?;

    match q.format.to_lowercase().as_str() {
        "json" => Ok(Json(spans).into_response()),
        "csv" => {
            let csv = spans_to_csv(&spans);
            Ok(([(header::CONTENT_TYPE, "text/csv; charset=utf-8")], csv).into_response())
        }
        other => Err(ApiError::BadRequest(format!(
            "unsupported export format '{other}', expected 'json' or 'csv'"
        ))),
    }
}

// Keep unused imports from triggering warnings if any enum variants are only referenced in serde payloads.
#[allow(dead_code)]
fn _type_assertions(_: MatchField, _: MatchType, _: PrivacyAction) {}
