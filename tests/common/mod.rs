#![allow(dead_code)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request};
use http_body_util::BodyExt;
use serde_json::Value;
use tokio::sync::RwLock;
use tower::ServiceExt;

use time_tracker::api::{build_router, AppState};
use time_tracker::pipeline::{DaemonRuntimeStatus, SharedDaemonStatus};
use time_tracker::storage::Storage;

pub fn test_app() -> (axum::Router, Storage, String) {
    let storage = Storage::open_in_memory().expect("in-memory db");
    let status: SharedDaemonStatus = Arc::new(RwLock::new(DaemonRuntimeStatus {
        tracking: true,
        is_afk: false,
        is_screen_locked: false,
        accessibility_granted: true,
        last_sample_ts: Some(1_700_000_060),
        current_app_name: Some("Terminal".to_string()),
    }));
    let token = "test-secret-token-123".to_string();
    let state = AppState {
        storage: storage.clone(),
        status,
        api_token: token.clone(),
        started_at: 1_700_000_000,
    };
    let origins = vec!["http://localhost:3000".to_string()];
    (build_router(state, &origins), storage, token)
}

pub async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = body_bytes(resp).await;
    serde_json::from_slice(&bytes).expect("json body")
}

pub async fn body_bytes(resp: axum::response::Response) -> Vec<u8> {
    resp.into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes()
        .to_vec()
}

pub async fn send(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> axum::response::Response {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    app.clone()
        .oneshot(builder.body(body).expect("request"))
        .await
        .expect("response")
}
