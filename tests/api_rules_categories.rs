mod common;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;

use common::{body_json, send, test_app};
use time_tracker::storage::NewSpan;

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
