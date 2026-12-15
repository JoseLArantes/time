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

#[tokio::test]
async fn query_and_export_endpoints_cover_filters_and_formats() {
    let (app, storage, token) = test_app();
    storage
        .insert_span(&NewSpan {
            start_ts: 1000,
            end_ts: 1200,
            bundle_id: Some("dev.zed.Zed"),
            app_name: "Zed",
            window_title: Some("lib.rs"),
            domain: Some("docs.rs"),
            is_afk: false,
        })
        .expect("active 1");
    storage
        .insert_span(&NewSpan {
            start_ts: 1200,
            end_ts: 1300,
            bundle_id: None,
            app_name: "Idle",
            window_title: None,
            domain: None,
            is_afk: true,
        })
        .expect("afk");
    storage
        .insert_span(&NewSpan {
            start_ts: 1500,
            end_ts: 1600,
            bundle_id: Some("com.apple.Safari"),
            app_name: "Safari",
            window_title: Some("News"),
            domain: Some("example.com"),
            is_afk: false,
        })
        .expect("active 2");

    let health = send(&app, Method::GET, "/api/v1/health", None, None).await;
    assert_eq!(health.status(), StatusCode::OK);
    let health_json = body_json(health).await;
    assert_eq!(health_json["schema_version"], 3);
    assert_eq!(health_json["version"], env!("CARGO_PKG_VERSION"));

    let status = send(&app, Method::GET, "/api/v1/status", Some(&token), None).await;
    assert_eq!(status.status(), StatusCode::OK);
    let status_json = body_json(status).await;
    assert_eq!(status_json["tracking"], true);
    assert_eq!(status_json["is_afk"], false);
    assert_eq!(status_json["is_screen_locked"], false);
    assert_eq!(status_json["accessibility_granted"], true);
    assert_eq!(status_json["last_sample_ts"], 1_700_000_060_i64);
    assert!(status_json["uptime_secs"].as_i64().unwrap() >= 0);

    let summary = send(
        &app,
        Method::GET,
        "/api/v1/summary?from=1000&to=2000",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(summary.status(), StatusCode::OK);
    let summary_json = body_json(summary).await;
    assert_eq!(summary_json["total_active_secs"], 300);
    assert_eq!(summary_json["total_afk_secs"], 100);
    assert_eq!(summary_json["by_app"].as_array().unwrap().len(), 2);

    let summary_afk = send(
        &app,
        Method::GET,
        "/api/v1/summary?from=1000&to=2000&include_afk=true",
        Some(&token),
        None,
    )
    .await;
    let summary_afk_json = body_json(summary_afk).await;
    assert_eq!(summary_afk_json["by_app"].as_array().unwrap().len(), 3);

    let timeline = send(
        &app,
        Method::GET,
        "/api/v1/timeline?from=1000&to=2000&include_afk=true&limit=2&offset=1",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(timeline.status(), StatusCode::OK);
    let timeline_json = body_json(timeline).await;
    let timeline_entries = timeline_json.as_array().unwrap();
    assert_eq!(timeline_entries.len(), 2);
    assert_eq!(timeline_entries[0]["app_name"], "Idle");
    assert_eq!(timeline_entries[1]["app_name"], "Zed");

    let events = send(
        &app,
        Method::GET,
        "/api/v1/events?from=1000&to=2000&include_afk=false&limit=1&offset=1",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(events.status(), StatusCode::OK);
    let events_json = body_json(events).await;
    let event_entries = events_json.as_array().unwrap();
    assert_eq!(event_entries.len(), 1);
    assert_eq!(event_entries[0]["app_name"], "Safari");

    let export_json = send(&app, Method::GET, "/api/v1/export", Some(&token), None).await;
    assert_eq!(export_json.status(), StatusCode::OK);
    let export_json_value = body_json(export_json).await;
    assert_eq!(export_json_value.as_array().unwrap().len(), 2);

    let export_upper = send(
        &app,
        Method::GET,
        "/api/v1/export?format=CSV&include_afk=true&from=1000&to=2000",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(export_upper.status(), StatusCode::OK);
    assert_eq!(
        export_upper.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/csv; charset=utf-8"
    );
    let csv = String::from_utf8(body_bytes(export_upper).await).expect("utf8");
    assert!(csv.contains("Zed"));
    assert!(csv.contains("Idle"));
    assert!(csv.contains("Safari"));

    let export_bad = send(
        &app,
        Method::GET,
        "/api/v1/export?format=xml",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(export_bad.status(), StatusCode::BAD_REQUEST);
    let export_bad_json = body_json(export_bad).await;
    assert!(export_bad_json["error"]
        .as_str()
        .unwrap()
        .contains("unsupported export format"));
}

#[tokio::test]
async fn category_and_rule_routes_cover_crud_and_error_mapping() {
    let (app, _storage, token) = test_app();

    let cats = send(&app, Method::GET, "/api/v1/categories", Some(&token), None).await;
    assert_eq!(cats.status(), StatusCode::OK);
    let cats_json = body_json(cats).await;
    assert_eq!(cats_json.as_array().unwrap().len(), 16);

    let invalid_cat = send(
        &app,
        Method::POST,
        "/api/v1/categories",
        Some(&token),
        Some(json!({ "name": "Bad", "productivity_score": 5 })),
    )
    .await;
    assert_eq!(invalid_cat.status(), StatusCode::BAD_REQUEST);

    let duplicate_cat = send(
        &app,
        Method::POST,
        "/api/v1/categories",
        Some(&token),
        Some(json!({ "name": "Uncategorized", "productivity_score": 0 })),
    )
    .await;
    assert_eq!(duplicate_cat.status(), StatusCode::CONFLICT);

    let created_cat = send(
        &app,
        Method::POST,
        "/api/v1/categories",
        Some(&token),
        Some(json!({
            "name": "Research",
            "productivity_score": 1,
            "color": "#123456"
        })),
    )
    .await;
    assert_eq!(created_cat.status(), StatusCode::CREATED);
    let cat_json = body_json(created_cat).await;
    let cat_id = cat_json["id"].as_i64().expect("category id");

    let updated_cat = send(
        &app,
        Method::PUT,
        &format!("/api/v1/categories/{cat_id}"),
        Some(&token),
        Some(json!({ "name": "Research 2", "productivity_score": 2 })),
    )
    .await;
    assert_eq!(updated_cat.status(), StatusCode::OK);
    let updated_cat_json = body_json(updated_cat).await;
    assert_eq!(updated_cat_json["name"], "Research 2");

    let update_missing_cat = send(
        &app,
        Method::PUT,
        "/api/v1/categories/9999",
        Some(&token),
        Some(json!({ "name": "Ghost", "productivity_score": 0 })),
    )
    .await;
    assert_eq!(update_missing_cat.status(), StatusCode::NOT_FOUND);

    let bad_rule = send(
        &app,
        Method::POST,
        "/api/v1/rules",
        Some(&token),
        Some(json!({
            "kind": "categorization",
            "category_id": cat_id,
            "priority": 10,
            "match_field": "app_name",
            "match_type": "regex",
            "pattern": "("
        })),
    )
    .await;
    assert_eq!(bad_rule.status(), StatusCode::BAD_REQUEST);

    let missing_cat_rule = send(
        &app,
        Method::POST,
        "/api/v1/rules",
        Some(&token),
        Some(json!({
            "kind": "categorization",
            "category_id": 9999,
            "priority": 10,
            "match_field": "app_name",
            "match_type": "exact",
            "pattern": "X"
        })),
    )
    .await;
    assert_eq!(missing_cat_rule.status(), StatusCode::NOT_FOUND);

    let created_rule = send(
        &app,
        Method::POST,
        "/api/v1/rules",
        Some(&token),
        Some(json!({
            "kind": "categorization",
            "category_id": cat_id,
            "priority": 999,
            "match_field": "domain",
            "match_type": "contains",
            "pattern": "research.example"
        })),
    )
    .await;
    assert_eq!(created_rule.status(), StatusCode::CREATED);
    let rule_json = body_json(created_rule).await;
    assert_eq!(rule_json["kind"], "categorization");
    let rule_id = rule_json["id"].as_i64().expect("rule id");

    let updated_rule = send(
        &app,
        Method::PUT,
        &format!("/api/v1/rules/{rule_id}"),
        Some(&token),
        Some(json!({
            "kind": "categorization",
            "category_id": cat_id,
            "priority": 5,
            "match_field": "app_name",
            "match_type": "exact",
            "pattern": "Lab"
        })),
    )
    .await;
    assert_eq!(updated_rule.status(), StatusCode::OK);

    let updated_missing_rule = send(
        &app,
        Method::PUT,
        "/api/v1/rules/9999",
        Some(&token),
        Some(json!({
            "kind": "categorization",
            "category_id": cat_id,
            "priority": 5,
            "match_field": "app_name",
            "match_type": "exact",
            "pattern": "Lab"
        })),
    )
    .await;
    assert_eq!(updated_missing_rule.status(), StatusCode::NOT_FOUND);

    let privacy_domain = send(
        &app,
        Method::POST,
        "/api/v1/rules",
        Some(&token),
        Some(json!({
            "kind": "privacy",
            "action": "ignore",
            "match_field": "domain",
            "match_type": "exact",
            "pattern": "secret.example"
        })),
    )
    .await;
    assert_eq!(privacy_domain.status(), StatusCode::BAD_REQUEST);

    let created_privacy = send(
        &app,
        Method::POST,
        "/api/v1/rules",
        Some(&token),
        Some(json!({
            "kind": "privacy",
            "action": "redact_title",
            "match_field": "app_name",
            "match_type": "contains",
            "pattern": "Bank"
        })),
    )
    .await;
    assert_eq!(created_privacy.status(), StatusCode::CREATED);
    let privacy_json = body_json(created_privacy).await;
    assert_eq!(privacy_json["kind"], "privacy");
    let privacy_id = privacy_json["id"].as_i64().expect("privacy id");

    let updated_privacy = send(
        &app,
        Method::PUT,
        &format!("/api/v1/rules/{privacy_id}"),
        Some(&token),
        Some(json!({
            "kind": "privacy",
            "action": "ignore",
            "match_field": "app_name",
            "match_type": "exact",
            "pattern": "Bank"
        })),
    )
    .await;
    assert_eq!(updated_privacy.status(), StatusCode::OK);
    let updated_privacy_json = body_json(updated_privacy).await;
    assert_eq!(updated_privacy_json["action"], "ignore");

    let rules = send(&app, Method::GET, "/api/v1/rules", Some(&token), None).await;
    assert_eq!(rules.status(), StatusCode::OK);
    let rules_json = body_json(rules).await;
    assert!(rules_json["categorization_rules"].as_array().unwrap().len() >= 150);
    assert!(rules_json["privacy_rules"].as_array().unwrap().len() >= 6);

    let bad_kind = send(
        &app,
        Method::DELETE,
        "/api/v1/rules/1?kind=unknown",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(bad_kind.status(), StatusCode::BAD_REQUEST);

    let delete_privacy = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/rules/{privacy_id}?kind=privacy"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(delete_privacy.status(), StatusCode::NO_CONTENT);

    let delete_privacy_missing = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/rules/{privacy_id}?kind=privacy"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(delete_privacy_missing.status(), StatusCode::NOT_FOUND);

    let delete_categorization = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/rules/{rule_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(delete_categorization.status(), StatusCode::NO_CONTENT);

    let delete_rule_missing = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/rules/{rule_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(delete_rule_missing.status(), StatusCode::NOT_FOUND);

    let delete_cat = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/categories/{cat_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(delete_cat.status(), StatusCode::NO_CONTENT);

    let delete_cat_missing = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/categories/{cat_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(delete_cat_missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn timer_routes_cover_empty_errors_and_partial_updates() {
    let (app, _storage, token) = test_app();

    let empty_timer = send(&app, Method::GET, "/api/v1/timer", Some(&token), None).await;
    assert_eq!(empty_timer.status(), StatusCode::OK);
    let empty_timer_json = body_json(empty_timer).await;
    assert!(empty_timer_json["active"].is_null());
    assert_eq!(empty_timer_json["entries"].as_array().unwrap().len(), 0);

    let stop_none = send(&app, Method::POST, "/api/v1/timer/stop", Some(&token), None).await;
    assert_eq!(stop_none.status(), StatusCode::OK);
    let stop_none_json = body_json(stop_none).await;
    assert!(stop_none_json["stopped"].is_null());

    let bad_start = send(
        &app,
        Method::POST,
        "/api/v1/timer/start",
        Some(&token),
        Some(json!({ "description": "Bad", "category_id": 9999 })),
    )
    .await;
    assert_eq!(bad_start.status(), StatusCode::NOT_FOUND);

    let started = send(
        &app,
        Method::POST,
        "/api/v1/timer/start",
        Some(&token),
        Some(json!({ "description": "  Deep work  ", "category_id": 1 })),
    )
    .await;
    assert_eq!(started.status(), StatusCode::CREATED);
    let started_json = body_json(started).await;
    assert_eq!(started_json["description"], "Deep work");
    assert!(started_json["category_name"].is_string());
    assert!(started_json["end_ts"].is_null());
    let started_id = started_json["id"].as_i64().expect("started id");

    let partial_update = send(
        &app,
        Method::PUT,
        &format!("/api/v1/timer/entries/{started_id}"),
        Some(&token),
        Some(json!({ "description": "Renamed" })),
    )
    .await;
    assert_eq!(partial_update.status(), StatusCode::OK);
    let partial_update_json = body_json(partial_update).await;
    assert_eq!(partial_update_json["description"], "Renamed");

    let invalid_entry = send(
        &app,
        Method::POST,
        "/api/v1/timer/entries",
        Some(&token),
        Some(json!({ "description": "Bad", "start_ts": 200, "end_ts": 100 })),
    )
    .await;
    assert_eq!(invalid_entry.status(), StatusCode::BAD_REQUEST);

    let missing_cat_entry = send(
        &app,
        Method::POST,
        "/api/v1/timer/entries",
        Some(&token),
        Some(json!({
            "description": "Bad cat",
            "category_id": 9999,
            "start_ts": 100,
            "end_ts": 200
        })),
    )
    .await;
    assert_eq!(missing_cat_entry.status(), StatusCode::NOT_FOUND);

    let created_entry = send(
        &app,
        Method::POST,
        "/api/v1/timer/entries",
        Some(&token),
        Some(json!({
            "description": "Entry",
            "category_id": 1,
            "start_ts": 100,
            "end_ts": 200
        })),
    )
    .await;
    assert_eq!(created_entry.status(), StatusCode::CREATED);
    let created_json = body_json(created_entry).await;
    let entry_id = created_json["id"].as_i64().expect("entry id");
    assert_eq!(created_json["duration_secs"], 100);

    let update_missing = send(
        &app,
        Method::PUT,
        "/api/v1/timer/entries/9999",
        Some(&token),
        Some(json!({ "description": "Ghost" })),
    )
    .await;
    assert_eq!(update_missing.status(), StatusCode::NOT_FOUND);

    let update_invalid = send(
        &app,
        Method::PUT,
        &format!("/api/v1/timer/entries/{entry_id}"),
        Some(&token),
        Some(json!({ "description": "Bad", "start_ts": 300, "end_ts": 250 })),
    )
    .await;
    assert_eq!(update_invalid.status(), StatusCode::BAD_REQUEST);

    let updated_entry = send(
        &app,
        Method::PUT,
        &format!("/api/v1/timer/entries/{entry_id}"),
        Some(&token),
        Some(json!({
            "description": "Entry 2",
            "category_id": 2,
            "start_ts": 150,
            "end_ts": 250
        })),
    )
    .await;
    assert_eq!(updated_entry.status(), StatusCode::OK);
    let updated_json = body_json(updated_entry).await;
    assert_eq!(updated_json["duration_secs"], 100);
    assert_eq!(updated_json["start_ts"], 150);

    let filtered_timer = send(
        &app,
        Method::GET,
        "/api/v1/timer?from=120&to=260&limit=1",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(filtered_timer.status(), StatusCode::OK);
    let filtered_json = body_json(filtered_timer).await;
    assert!(filtered_json["active"].is_object());
    assert_eq!(filtered_json["entries"].as_array().unwrap().len(), 1);

    let delete_missing = send(
        &app,
        Method::DELETE,
        "/api/v1/timer/entries/9999",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(delete_missing.status(), StatusCode::NOT_FOUND);

    let deleted = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/timer/entries/{entry_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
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
