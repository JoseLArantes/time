mod common;

use axum::http::{Method, StatusCode};
use serde_json::json;

use common::{raw_body, TestHarness};
use time_tracker::storage::NewSpan;

#[tokio::test]
async fn categories_rules_crud_and_retroactive_summary_work() {
    let api = TestHarness::new();
    api.storage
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

    let (before_status, before_json) = api
        .send_json(Method::GET, "/api/v1/summary?from=900&to=2000", None)
        .await;
    assert_eq!(before_status, StatusCode::OK);
    assert_eq!(before_json["total_active_secs"], 600);
    assert_eq!(
        before_json["by_category"][0]["category_name"],
        "Uncategorized"
    );

    let (create_status, cat_json) = api
        .send_json(
            Method::POST,
            "/api/v1/categories",
            Some(json!({
                "name": "Writing",
                "productivity_score": 2,
                "color": "#22C55E"
            })),
        )
        .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let cat_id = cat_json["id"].as_i64().unwrap();

    let (rule_status, _) = api
        .send_json(
            Method::POST,
            "/api/v1/rules",
            Some(json!({
                "kind": "categorization",
                "category_id": cat_id,
                "priority": 100,
                "match_field": "app_name",
                "match_type": "exact",
                "pattern": "CustomNotes"
            })),
        )
        .await;
    assert_eq!(rule_status, StatusCode::CREATED);

    let (_, after_json) = api
        .send_json(Method::GET, "/api/v1/summary?from=900&to=2000", None)
        .await;
    assert_eq!(after_json["by_category"][0]["category_name"], "Writing");
    assert_eq!(after_json["by_category"][0]["duration_secs"], 600);
    assert_eq!(after_json["productivity_pulse"], 100.0);

    let (timeline_status, timeline) = api
        .send_json(Method::GET, "/api/v1/timeline?from=900&to=2000", None)
        .await;
    assert_eq!(timeline_status, StatusCode::OK);
    assert_eq!(timeline.as_array().unwrap().len(), 1);
    assert_eq!(timeline[0]["category_name"], "Writing");

    let csv_resp = api
        .authed(Method::GET, "/api/v1/export?format=csv", None)
        .await;
    assert_eq!(csv_resp.status(), StatusCode::OK);
    let csv = String::from_utf8(raw_body(csv_resp).await).unwrap();
    assert!(csv.contains("CustomNotes"));
    assert!(csv.contains("600"));
}

#[tokio::test]
async fn category_and_rule_routes_cover_crud_and_error_mapping() {
    let api = TestHarness::new();

    let (cats_status, cats_json) = api.send_json(Method::GET, "/api/v1/categories", None).await;
    assert_eq!(cats_status, StatusCode::OK);
    assert_eq!(cats_json.as_array().unwrap().len(), 16);

    let (invalid_status, _) = api
        .send_json(
            Method::POST,
            "/api/v1/categories",
            Some(json!({ "name": "Bad", "productivity_score": 5 })),
        )
        .await;
    assert_eq!(invalid_status, StatusCode::BAD_REQUEST);

    let (duplicate_status, _) = api
        .send_json(
            Method::POST,
            "/api/v1/categories",
            Some(json!({ "name": "Uncategorized", "productivity_score": 0 })),
        )
        .await;
    assert_eq!(duplicate_status, StatusCode::CONFLICT);

    let (created_status, cat_json) = api
        .send_json(
            Method::POST,
            "/api/v1/categories",
            Some(json!({
                "name": "Research",
                "productivity_score": 1,
                "color": "#123456"
            })),
        )
        .await;
    assert_eq!(created_status, StatusCode::CREATED);
    let cat_id = cat_json["id"].as_i64().expect("category id");

    let (updated_status, updated_cat_json) = api
        .send_json(
            Method::PUT,
            &format!("/api/v1/categories/{cat_id}"),
            Some(json!({ "name": "Research 2", "productivity_score": 2 })),
        )
        .await;
    assert_eq!(updated_status, StatusCode::OK);
    assert_eq!(updated_cat_json["name"], "Research 2");

    let (missing_cat_status, _) = api
        .send_json(
            Method::PUT,
            "/api/v1/categories/9999",
            Some(json!({ "name": "Ghost", "productivity_score": 0 })),
        )
        .await;
    assert_eq!(missing_cat_status, StatusCode::NOT_FOUND);

    let (bad_rule_status, _) = api
        .send_json(
            Method::POST,
            "/api/v1/rules",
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
    assert_eq!(bad_rule_status, StatusCode::BAD_REQUEST);

    let (missing_cat_rule_status, _) = api
        .send_json(
            Method::POST,
            "/api/v1/rules",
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
    assert_eq!(missing_cat_rule_status, StatusCode::NOT_FOUND);

    let (created_rule_status, rule_json) = api
        .send_json(
            Method::POST,
            "/api/v1/rules",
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
    assert_eq!(created_rule_status, StatusCode::CREATED);
    assert_eq!(rule_json["kind"], "categorization");
    let rule_id = rule_json["id"].as_i64().expect("rule id");

    let (updated_rule_status, _) = api
        .send_json(
            Method::PUT,
            &format!("/api/v1/rules/{rule_id}"),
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
    assert_eq!(updated_rule_status, StatusCode::OK);

    let (updated_missing_status, _) = api
        .send_json(
            Method::PUT,
            "/api/v1/rules/9999",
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
    assert_eq!(updated_missing_status, StatusCode::NOT_FOUND);

    let (privacy_domain_status, _) = api
        .send_json(
            Method::POST,
            "/api/v1/rules",
            Some(json!({
                "kind": "privacy",
                "action": "ignore",
                "match_field": "domain",
                "match_type": "exact",
                "pattern": "secret.example"
            })),
        )
        .await;
    assert_eq!(privacy_domain_status, StatusCode::BAD_REQUEST);

    let (created_privacy_status, privacy_json) = api
        .send_json(
            Method::POST,
            "/api/v1/rules",
            Some(json!({
                "kind": "privacy",
                "action": "redact_title",
                "match_field": "app_name",
                "match_type": "contains",
                "pattern": "Bank"
            })),
        )
        .await;
    assert_eq!(created_privacy_status, StatusCode::CREATED);
    assert_eq!(privacy_json["kind"], "privacy");
    let privacy_id = privacy_json["id"].as_i64().expect("privacy id");

    let (updated_privacy_status, updated_privacy_json) = api
        .send_json(
            Method::PUT,
            &format!("/api/v1/rules/{privacy_id}"),
            Some(json!({
                "kind": "privacy",
                "action": "ignore",
                "match_field": "app_name",
                "match_type": "exact",
                "pattern": "Bank"
            })),
        )
        .await;
    assert_eq!(updated_privacy_status, StatusCode::OK);
    assert_eq!(updated_privacy_json["action"], "ignore");

    let (rules_status, rules_json) = api.send_json(Method::GET, "/api/v1/rules", None).await;
    assert_eq!(rules_status, StatusCode::OK);
    assert!(rules_json["categorization_rules"].as_array().unwrap().len() >= 150);
    assert!(rules_json["privacy_rules"].as_array().unwrap().len() >= 6);

    let (bad_kind_status, _) = api
        .send_json(Method::DELETE, "/api/v1/rules/1?kind=unknown", None)
        .await;
    assert_eq!(bad_kind_status, StatusCode::BAD_REQUEST);

    let (delete_privacy_status, _) = api
        .send_json(
            Method::DELETE,
            &format!("/api/v1/rules/{privacy_id}?kind=privacy"),
            None,
        )
        .await;
    assert_eq!(delete_privacy_status, StatusCode::NO_CONTENT);

    let (delete_privacy_missing_status, _) = api
        .send_json(
            Method::DELETE,
            &format!("/api/v1/rules/{privacy_id}?kind=privacy"),
            None,
        )
        .await;
    assert_eq!(delete_privacy_missing_status, StatusCode::NOT_FOUND);

    let (delete_categorization_status, _) = api
        .send_json(Method::DELETE, &format!("/api/v1/rules/{rule_id}"), None)
        .await;
    assert_eq!(delete_categorization_status, StatusCode::NO_CONTENT);

    let (delete_rule_missing_status, _) = api
        .send_json(Method::DELETE, &format!("/api/v1/rules/{rule_id}"), None)
        .await;
    assert_eq!(delete_rule_missing_status, StatusCode::NOT_FOUND);

    let (delete_cat_status, _) = api
        .send_json(
            Method::DELETE,
            &format!("/api/v1/categories/{cat_id}"),
            None,
        )
        .await;
    assert_eq!(delete_cat_status, StatusCode::NO_CONTENT);

    let (delete_cat_missing_status, _) = api
        .send_json(
            Method::DELETE,
            &format!("/api/v1/categories/{cat_id}"),
            None,
        )
        .await;
    assert_eq!(delete_cat_missing_status, StatusCode::NOT_FOUND);
}
