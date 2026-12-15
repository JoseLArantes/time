mod common;

use axum::http::{header, Method, StatusCode};

use common::{json_body, TestHarness};

#[tokio::test]
async fn health_is_public_and_protected_endpoints_require_bearer_auth() {
    let api = TestHarness::new();

    let health = api
        .send(Method::GET, "/api/v1/health", None, &[], None)
        .await;
    assert_eq!(health.status(), StatusCode::OK);
    let health = json_body(health).await;
    assert_eq!(health["status"], "ok");

    let unauth = api
        .send(Method::GET, "/api/v1/status", None, &[], None)
        .await;
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let (status, body) = api.send_json(Method::GET, "/api/v1/status", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["tracking"], true);
    assert_eq!(body["current_app_name"], "Terminal");
}

#[tokio::test]
async fn cors_allows_configured_origin_and_blocks_unknown_origin() {
    let api = TestHarness::new();

    let allowed = api
        .send(
            Method::GET,
            "/api/v1/status",
            Some(&api.token.clone()),
            &[(header::ORIGIN.as_str(), "http://localhost:3000")],
            None,
        )
        .await;
    assert_eq!(
        allowed.headers().get(header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some(&"http://localhost:3000".parse().unwrap())
    );

    let blocked = api
        .send(
            Method::GET,
            "/api/v1/status",
            Some(&api.token.clone()),
            &[(header::ORIGIN.as_str(), "https://evil.example.com")],
            None,
        )
        .await;
    assert!(blocked
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());
}

#[tokio::test]
async fn auth_rejects_malformed_or_wrong_credentials_and_ignores_invalid_origins() {
    let api = TestHarness::new();

    let wrong_scheme = api
        .send(
            Method::GET,
            "/api/v1/status",
            None,
            &[(header::AUTHORIZATION.as_str(), "Basic abc")],
            None,
        )
        .await;
    assert_eq!(wrong_scheme.status(), StatusCode::UNAUTHORIZED);
    let wrong_scheme = json_body(wrong_scheme).await;
    assert_eq!(wrong_scheme["error"], "unauthorized");

    let wrong_token = api
        .send(Method::GET, "/api/v1/status", Some("nope"), &[], None)
        .await;
    assert_eq!(wrong_token.status(), StatusCode::UNAUTHORIZED);

    let preflight = api
        .send(
            Method::OPTIONS,
            "/api/v1/status",
            None,
            &[
                (header::ORIGIN.as_str(), "http://localhost:3000"),
                (header::ACCESS_CONTROL_REQUEST_METHOD.as_str(), "GET"),
                (
                    header::ACCESS_CONTROL_REQUEST_HEADERS.as_str(),
                    "authorization,content-type",
                ),
            ],
            None,
        )
        .await;
    assert_eq!(preflight.status(), StatusCode::OK);
    assert_eq!(
        preflight
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "http://localhost:3000"
    );

    let invalid = TestHarness::with_origins(&["not a valid header\n"]);
    let resp = invalid
        .send(
            Method::GET,
            "/api/v1/health",
            None,
            &[(header::ORIGIN.as_str(), "http://localhost:3000")],
            None,
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());
}
