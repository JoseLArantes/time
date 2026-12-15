mod common;

use axum::http::{header, Method, StatusCode};

use common::{json_body, raw_body, TestHarness};
use time_tracker::storage::NewSpan;

#[tokio::test]
async fn query_and_export_endpoints_cover_filters_and_formats() {
    let api = TestHarness::new();
    api.storage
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
    api.storage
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
    api.storage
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

    let health = api
        .send(Method::GET, "/api/v1/health", None, &[], None)
        .await;
    assert_eq!(health.status(), StatusCode::OK);
    let health_json = json_body(health).await;
    assert_eq!(health_json["schema_version"], 3);
    assert_eq!(health_json["version"], env!("CARGO_PKG_VERSION"));

    let (status, status_json) = api.send_json(Method::GET, "/api/v1/status", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(status_json["tracking"], true);
    assert_eq!(status_json["is_afk"], false);
    assert_eq!(status_json["is_screen_locked"], false);
    assert_eq!(status_json["accessibility_granted"], true);
    assert_eq!(status_json["last_sample_ts"], 1_700_000_060_i64);
    assert!(status_json["uptime_secs"].as_i64().unwrap() >= 0);

    let (summary_status, summary_json) = api
        .send_json(Method::GET, "/api/v1/summary?from=1000&to=2000", None)
        .await;
    assert_eq!(summary_status, StatusCode::OK);
    assert_eq!(summary_json["total_active_secs"], 300);
    assert_eq!(summary_json["total_afk_secs"], 100);
    assert_eq!(summary_json["by_app"].as_array().unwrap().len(), 2);

    let (_, summary_afk_json) = api
        .send_json(
            Method::GET,
            "/api/v1/summary?from=1000&to=2000&include_afk=true",
            None,
        )
        .await;
    assert_eq!(summary_afk_json["by_app"].as_array().unwrap().len(), 3);

    let (timeline_status, timeline_json) = api
        .send_json(
            Method::GET,
            "/api/v1/timeline?from=1000&to=2000&include_afk=true&limit=2&offset=1",
            None,
        )
        .await;
    assert_eq!(timeline_status, StatusCode::OK);
    let timeline_entries = timeline_json.as_array().unwrap();
    assert_eq!(timeline_entries.len(), 2);
    assert_eq!(timeline_entries[0]["app_name"], "Idle");
    assert_eq!(timeline_entries[1]["app_name"], "Zed");

    let (events_status, events_json) = api
        .send_json(
            Method::GET,
            "/api/v1/events?from=1000&to=2000&include_afk=false&limit=1&offset=1",
            None,
        )
        .await;
    assert_eq!(events_status, StatusCode::OK);
    let event_entries = events_json.as_array().unwrap();
    assert_eq!(event_entries.len(), 1);
    assert_eq!(event_entries[0]["app_name"], "Safari");

    let (export_status, export_json_value) =
        api.send_json(Method::GET, "/api/v1/export", None).await;
    assert_eq!(export_status, StatusCode::OK);
    assert_eq!(export_json_value.as_array().unwrap().len(), 2);

    let export_upper = api
        .authed(
            Method::GET,
            "/api/v1/export?format=CSV&include_afk=true&from=1000&to=2000",
            None,
        )
        .await;
    assert_eq!(export_upper.status(), StatusCode::OK);
    assert_eq!(
        export_upper.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/csv; charset=utf-8"
    );
    let csv = String::from_utf8(raw_body(export_upper).await).expect("utf8");
    assert!(csv.contains("Zed"));
    assert!(csv.contains("Idle"));
    assert!(csv.contains("Safari"));

    let (bad_status, export_bad_json) = api
        .send_json(Method::GET, "/api/v1/export?format=xml", None)
        .await;
    assert_eq!(bad_status, StatusCode::BAD_REQUEST);
    assert!(export_bad_json["error"]
        .as_str()
        .unwrap()
        .contains("unsupported export format"));
}
