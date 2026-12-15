use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::sync::RwLock;
use tower::ServiceExt;

use time_tracker::api::{build_router, AppState};
use time_tracker::pipeline::{DaemonRuntimeStatus, SharedDaemonStatus};
use time_tracker::storage::{NewSpan, Storage};

fn test_app() -> (axum::Router, Storage, String) {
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

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = body_bytes(resp).await;
    serde_json::from_slice(&bytes).expect("json body")
}

async fn body_bytes(resp: axum::response::Response) -> Vec<u8> {
    resp.into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes()
        .to_vec()
}

async fn send(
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
async fn categories_rules_crud_and_retroactive_summary_work() {
    let (app, storage, token) = test_app();

    storage
        .insert_span(&NewSpan {
            start_ts: 1000,
            end_ts: 1600,
            bundle_id: Some("com.example.CustomNotes"),
            app_name: "CustomNotes",
            window_title: Some("Architecture Spec"),
            domain: None,
            is_afk: false,
        })
        .expect("insert span");

    // Initially Uncategorized
    let summary_before = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/summary?from=900&to=2000")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(summary_before.status(), StatusCode::OK);
    let before_json = body_json(summary_before).await;
    assert_eq!(before_json["total_active_secs"], 600);
    assert_eq!(
        before_json["by_category"][0]["category_name"],
        "Uncategorized"
    );

    // Create new category
    let create_cat = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/categories")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "name": "Writing",
                        "productivity_score": 2,
                        "color": "#22C55E"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_cat.status(), StatusCode::CREATED);
    let cat_json = body_json(create_cat).await;
    let cat_id = cat_json["id"].as_i64().unwrap();

    // Create categorization rule
    let create_rule = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/rules")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "kind": "categorization",
                        "category_id": cat_id,
                        "priority": 100,
                        "match_field": "app_name",
                        "match_type": "exact",
                        "pattern": "CustomNotes"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_rule.status(), StatusCode::CREATED);

    // Summary now retroactively categorizes the span as Writing
    let summary_after = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/summary?from=900&to=2000")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let after_json = body_json(summary_after).await;
    assert_eq!(after_json["by_category"][0]["category_name"], "Writing");
    assert_eq!(after_json["by_category"][0]["duration_secs"], 600);
    assert_eq!(after_json["productivity_pulse"], 100.0);

    // Timeline & CSV export
    let timeline_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/timeline?from=900&to=2000")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(timeline_resp.status(), StatusCode::OK);
    let timeline = body_json(timeline_resp).await;
    assert_eq!(timeline.as_array().unwrap().len(), 1);
    assert_eq!(timeline[0]["category_name"], "Writing");

    let csv_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/export?format=csv")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(csv_resp.status(), StatusCode::OK);
    let csv_bytes = csv_resp.into_body().collect().await.unwrap().to_bytes();
    let csv_str = String::from_utf8(csv_bytes.to_vec()).unwrap();
    assert!(csv_str.contains("CustomNotes"));
    assert!(csv_str.contains("600"));
}

#[tokio::test]
async fn manual_timer_lifecycle_works() {
    let (app, _storage, token) = test_app();

    // Start a timer
    let start_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/timer/start")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "description": "Deep focus sprint" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(start_resp.status(), StatusCode::CREATED);
    let started = body_json(start_resp).await;
    assert_eq!(started["description"], "Deep focus sprint");
    assert!(started["end_ts"].is_null());

    // Fetch timer list -> active should be present
    let list_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/timer")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_resp.status(), StatusCode::OK);
    let list_json = body_json(list_resp).await;
    assert_eq!(list_json["active"]["description"], "Deep focus sprint");

    // Stop active timer
    let stop_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/timer/stop")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(stop_resp.status(), StatusCode::OK);
    let stop_json = body_json(stop_resp).await;
    assert!(stop_json["stopped"]["end_ts"].is_number());

    // Create manual entry, update, and delete
    let create_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/timer/entries")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "description": "Design review",
                        "start_ts": 1000,
                        "end_ts": 1900
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let created = body_json(create_resp).await;
    let entry_id = created["id"].as_i64().unwrap();

    let update_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/v1/timer/entries/{entry_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "description": "Design review (updated)" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(update_resp.status(), StatusCode::OK);
    let updated = body_json(update_resp).await;
    assert_eq!(updated["description"], "Design review (updated)");

    let del_resp = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/timer/entries/{entry_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);
}
