#![allow(dead_code)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::response::Response;
use http_body_util::BodyExt;
use serde_json::Value;
use tokio::sync::RwLock;
use tower::ServiceExt;

use time_tracker::api::{build_router, AppState};
use time_tracker::pipeline::{DaemonRuntimeStatus, SharedDaemonStatus};
use time_tracker::storage::Storage;

/// In-memory daemon and router. Requests go through `tower::ServiceExt::oneshot`.
pub struct TestHarness {
    pub app: axum::Router,
    pub storage: Storage,
    pub token: String,
}

impl TestHarness {
    pub fn new() -> Self {
        Self::with_origins(&["http://localhost:3000"])
    }

    pub fn with_origins(origins: &[&str]) -> Self {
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
        let origins: Vec<String> = origins.iter().map(|origin| (*origin).to_string()).collect();
        Self {
            app: build_router(state, &origins),
            storage,
            token,
        }
    }

    /// Authenticated request. `body` is sent as JSON when present.
    pub async fn authed(&self, method: Method, uri: &str, body: Option<Value>) -> Response {
        let token = self.token.clone();
        self.send(method, uri, Some(&token), &[], body).await
    }

    pub async fn send(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> Response {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let body = match body {
            Some(value) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        self.app
            .clone()
            .oneshot(builder.body(body).expect("request"))
            .await
            .expect("response")
    }

    /// Authenticated call that returns the status and a JSON body.
    /// Empty responses become `Value::Null`.
    pub async fn send_json(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let response = self.authed(method, uri, body).await;
        let status = response.status();
        if status == StatusCode::NO_CONTENT {
            return (status, Value::Null);
        }
        (status, json_body(response).await)
    }
}

pub async fn json_body(resp: Response) -> Value {
    let bytes = raw_body(resp).await;
    if bytes.is_empty() {
        return Value::Null;
    }
    serde_json::from_slice(&bytes).expect("json body")
}

pub async fn raw_body(resp: Response) -> Vec<u8> {
    resp.into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes()
        .to_vec()
}
