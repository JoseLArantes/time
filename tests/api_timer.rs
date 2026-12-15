mod common;

use axum::http::{Method, StatusCode};
use serde_json::json;

use common::TestHarness;

#[tokio::test]
async fn manual_timer_lifecycle_works() {
    let api = TestHarness::new();

    let (start_status, started) = api
        .send_json(
            Method::POST,
            "/api/v1/timer/start",
            Some(json!({ "description": "Deep focus sprint" })),
        )
        .await;
    assert_eq!(start_status, StatusCode::CREATED);
    assert_eq!(started["description"], "Deep focus sprint");
    assert!(started["end_ts"].is_null());

    let (list_status, list_json) = api.send_json(Method::GET, "/api/v1/timer", None).await;
    assert_eq!(list_status, StatusCode::OK);
    assert_eq!(list_json["active"]["description"], "Deep focus sprint");

    let (stop_status, stop_json) = api
        .send_json(Method::POST, "/api/v1/timer/stop", None)
        .await;
    assert_eq!(stop_status, StatusCode::OK);
    assert!(stop_json["stopped"]["end_ts"].is_number());

    let (create_status, created) = api
        .send_json(
            Method::POST,
            "/api/v1/timer/entries",
            Some(json!({
                "description": "Design review",
                "start_ts": 1000,
                "end_ts": 1900
            })),
        )
        .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let entry_id = created["id"].as_i64().unwrap();

    let (update_status, updated) = api
        .send_json(
            Method::PUT,
            &format!("/api/v1/timer/entries/{entry_id}"),
            Some(json!({ "description": "Design review (updated)" })),
        )
        .await;
    assert_eq!(update_status, StatusCode::OK);
    assert_eq!(updated["description"], "Design review (updated)");

    let (delete_status, _) = api
        .send_json(
            Method::DELETE,
            &format!("/api/v1/timer/entries/{entry_id}"),
            None,
        )
        .await;
    assert_eq!(delete_status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn timer_routes_cover_empty_errors_and_partial_updates() {
    let api = TestHarness::new();

    let (empty_status, empty_timer_json) = api.send_json(Method::GET, "/api/v1/timer", None).await;
    assert_eq!(empty_status, StatusCode::OK);
    assert!(empty_timer_json["active"].is_null());
    assert_eq!(empty_timer_json["entries"].as_array().unwrap().len(), 0);

    let (stop_status, stop_none_json) = api
        .send_json(Method::POST, "/api/v1/timer/stop", None)
        .await;
    assert_eq!(stop_status, StatusCode::OK);
    assert!(stop_none_json["stopped"].is_null());

    let (bad_start_status, _) = api
        .send_json(
            Method::POST,
            "/api/v1/timer/start",
            Some(json!({ "description": "Bad", "category_id": 9999 })),
        )
        .await;
    assert_eq!(bad_start_status, StatusCode::NOT_FOUND);

    let (started_status, started_json) = api
        .send_json(
            Method::POST,
            "/api/v1/timer/start",
            Some(json!({ "description": "  Deep work  ", "category_id": 1 })),
        )
        .await;
    assert_eq!(started_status, StatusCode::CREATED);
    assert_eq!(started_json["description"], "Deep work");
    assert!(started_json["category_name"].is_string());
    assert!(started_json["end_ts"].is_null());
    let started_id = started_json["id"].as_i64().expect("started id");

    let (partial_status, partial_update_json) = api
        .send_json(
            Method::PUT,
            &format!("/api/v1/timer/entries/{started_id}"),
            Some(json!({ "description": "Renamed" })),
        )
        .await;
    assert_eq!(partial_status, StatusCode::OK);
    assert_eq!(partial_update_json["description"], "Renamed");

    let (invalid_status, _) = api
        .send_json(
            Method::POST,
            "/api/v1/timer/entries",
            Some(json!({ "description": "Bad", "start_ts": 200, "end_ts": 100 })),
        )
        .await;
    assert_eq!(invalid_status, StatusCode::BAD_REQUEST);

    let (missing_cat_status, _) = api
        .send_json(
            Method::POST,
            "/api/v1/timer/entries",
            Some(json!({
                "description": "Bad cat",
                "category_id": 9999,
                "start_ts": 100,
                "end_ts": 200
            })),
        )
        .await;
    assert_eq!(missing_cat_status, StatusCode::NOT_FOUND);

    let (created_status, created_json) = api
        .send_json(
            Method::POST,
            "/api/v1/timer/entries",
            Some(json!({
                "description": "Entry",
                "category_id": 1,
                "start_ts": 100,
                "end_ts": 200
            })),
        )
        .await;
    assert_eq!(created_status, StatusCode::CREATED);
    let entry_id = created_json["id"].as_i64().expect("entry id");
    assert_eq!(created_json["duration_secs"], 100);

    let (update_missing_status, _) = api
        .send_json(
            Method::PUT,
            "/api/v1/timer/entries/9999",
            Some(json!({ "description": "Ghost" })),
        )
        .await;
    assert_eq!(update_missing_status, StatusCode::NOT_FOUND);

    let (update_invalid_status, _) = api
        .send_json(
            Method::PUT,
            &format!("/api/v1/timer/entries/{entry_id}"),
            Some(json!({ "description": "Bad", "start_ts": 300, "end_ts": 250 })),
        )
        .await;
    assert_eq!(update_invalid_status, StatusCode::BAD_REQUEST);

    let (updated_status, updated_json) = api
        .send_json(
            Method::PUT,
            &format!("/api/v1/timer/entries/{entry_id}"),
            Some(json!({
                "description": "Entry 2",
                "category_id": 2,
                "start_ts": 150,
                "end_ts": 250
            })),
        )
        .await;
    assert_eq!(updated_status, StatusCode::OK);
    assert_eq!(updated_json["duration_secs"], 100);
    assert_eq!(updated_json["start_ts"], 150);

    let (filtered_status, filtered_json) = api
        .send_json(Method::GET, "/api/v1/timer?from=120&to=260&limit=1", None)
        .await;
    assert_eq!(filtered_status, StatusCode::OK);
    assert!(filtered_json["active"].is_object());
    assert_eq!(filtered_json["entries"].as_array().unwrap().len(), 1);

    let (delete_missing_status, _) = api
        .send_json(Method::DELETE, "/api/v1/timer/entries/9999", None)
        .await;
    assert_eq!(delete_missing_status, StatusCode::NOT_FOUND);

    let (deleted_status, _) = api
        .send_json(
            Method::DELETE,
            &format!("/api/v1/timer/entries/{entry_id}"),
            None,
        )
        .await;
    assert_eq!(deleted_status, StatusCode::NO_CONTENT);
}
