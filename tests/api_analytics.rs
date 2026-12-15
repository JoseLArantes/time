mod common;

use axum::http::{header, Method, StatusCode};

use common::{body_bytes, body_json, send, test_app};
use time_tracker::storage::NewSpan;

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
