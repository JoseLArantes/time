mod common;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use serde_json::json;
use tower::ServiceExt;

use common::{body_json, send, test_app};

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
