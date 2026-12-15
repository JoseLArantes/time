mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use tokio::sync::RwLock;
use tower::ServiceExt;

use common::{body_json, send, test_app};
use time_tracker::api::{build_router, AppState};
use time_tracker::pipeline::{DaemonRuntimeStatus, SharedDaemonStatus};

#[tokio::test]
async fn health_is_public_and_protected_endpoints_require_bearer_auth() {
    let (app, _storage, token) = test_app();

    let health_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health_resp.status(), StatusCode::OK);
    let health = body_json(health_resp).await;
    assert_eq!(health["status"], "ok");

    let unauth_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_resp.status(), StatusCode::UNAUTHORIZED);

    let auth_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/status")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(auth_resp.status(), StatusCode::OK);
    let status = body_json(auth_resp).await;
    assert_eq!(status["tracking"], true);
    assert_eq!(status["current_app_name"], "Terminal");
}

#[tokio::test]
async fn cors_allows_configured_origin_and_blocks_unknown_origin() {
    let (app, _storage, token) = test_app();

    let allowed = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/status")
                .header(header::ORIGIN, "http://localhost:3000")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        allowed.headers().get(header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some(&"http://localhost:3000".parse().unwrap())
    );

    let blocked = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/status")
                .header(header::ORIGIN, "https://evil.example.com")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(blocked
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());
}

#[tokio::test]
async fn auth_rejects_malformed_or_wrong_credentials_and_ignores_invalid_origins() {
    let (app, storage, token) = test_app();

    let wrong_scheme = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/status")
                .header(header::AUTHORIZATION, "Basic abc")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_scheme.status(), StatusCode::UNAUTHORIZED);
    let wrong_scheme_json = body_json(wrong_scheme).await;
    assert_eq!(wrong_scheme_json["error"], "unauthorized");

    let wrong_token = send(&app, Method::GET, "/api/v1/status", Some("nope"), None).await;
    assert_eq!(wrong_token.status(), StatusCode::UNAUTHORIZED);

    let preflight = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/api/v1/status")
                .header(header::ORIGIN, "http://localhost:3000")
                .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
                .header(
                    header::ACCESS_CONTROL_REQUEST_HEADERS,
                    "authorization,content-type",
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(preflight.status(), StatusCode::OK);
    assert_eq!(
        preflight
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "http://localhost:3000"
    );

    let status: SharedDaemonStatus = Arc::new(RwLock::new(DaemonRuntimeStatus::default()));
    let state = AppState {
        storage,
        status,
        api_token: token,
        started_at: 0,
    };
    let app_invalid_origin = build_router(state, &["not a valid header\n".to_string()]);
    let resp = app_invalid_origin
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header(header::ORIGIN, "http://localhost:3000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());
}
