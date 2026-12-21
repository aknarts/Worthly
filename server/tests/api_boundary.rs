use axum::{
    body::Body,
    http::{header, HeaderValue, Request, StatusCode},
};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};
use tower::ServiceExt;
use worthly_server::api::{router, AppState};

const ORIGIN: &str = "http://127.0.0.1:8080";

fn unused_database() -> MySqlPool {
    MySqlPoolOptions::new()
        .connect_lazy("mysql://unused@127.0.0.1:1/unused")
        .expect("valid unused database address")
}

#[tokio::test]
async fn portfolio_reads_require_a_session_and_are_never_cached() {
    let app = router(AppState::new(unused_database(), HeaderValue::from_static(ORIGIN)).unwrap());
    for path in [
        "/api/portfolio",
        "/api/dividends/summary",
        "/api/earnings",
        "/api/cash-flows?from=2024-01-01&through=2024-02-01",
    ] {
        let response = app
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }
}

#[tokio::test]
async fn mutations_require_the_exact_origin_and_request_header_before_authentication() {
    let app = router(AppState::new(unused_database(), HeaderValue::from_static(ORIGIN)).unwrap());
    for (origin, request_header, status) in [
        ("http://127.0.0.1:8090", Some("1"), StatusCode::FORBIDDEN),
        (ORIGIN, None, StatusCode::FORBIDDEN),
        (ORIGIN, Some("1"), StatusCode::UNAUTHORIZED),
    ] {
        let mut request = Request::delete("/api/snapshots/1")
            .header(header::ORIGIN, origin)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(value) = request_header {
            request = request.header("X-Worthly-Request", value);
        }
        let response = app
            .clone()
            .oneshot(request.body(Body::from(r#"{"revision":"1"}"#)).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
}

#[tokio::test]
async fn agent_api_rejects_browser_origins_and_requests_without_a_bearer_credential() {
    let app = router(AppState::new(unused_database(), HeaderValue::from_static(ORIGIN)).unwrap());
    let unauthorized = app
        .clone()
        .oneshot(
            Request::get("/agent/platforms")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(unauthorized.headers()[header::CACHE_CONTROL], "no-store");

    let browser = app
        .oneshot(
            Request::get("/agent/platforms")
                .header(header::ORIGIN, ORIGIN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(browser.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn trading212_requests_require_same_origin_and_session() {
    let app = router(AppState::new(unused_database(), HeaderValue::from_static(ORIGIN)).unwrap());
    for (action, body) in [
        (
            "preview",
            r#"{"platform":"Trading 212","api_key":"synthetic","demo":false}"#,
        ),
        ("apply", r#"{"preview_id":"synthetic"}"#),
    ] {
        for (origin, status) in [
            ("http://127.0.0.1:8090", StatusCode::FORBIDDEN),
            (ORIGIN, StatusCode::UNAUTHORIZED),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::post(format!("/api/dividends/import/trading212/{action}"))
                        .header(header::ORIGIN, origin)
                        .header(header::CONTENT_TYPE, "application/json")
                        .header("X-Worthly-Request", "1")
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
    }
}

#[tokio::test]
async fn earnings_writes_require_same_origin_and_session() {
    let app = router(AppState::new(unused_database(), HeaderValue::from_static(ORIGIN)).unwrap());
    for (request, body) in [
        (
            Request::post("/api/earnings"),
            r#"{"period":"2025-01-01","currency":"CZK","amounts":{"gross_pay":"100"}}"#,
        ),
        (
            Request::put("/api/earnings/1"),
            r#"{"revision":"1","entry":{"period":"2025-01-01","currency":"CZK","amounts":{"gross_pay":"100"}}}"#,
        ),
        (
            Request::put("/api/earnings/settings"),
            r#"{"assumptions":{"weekdays":260,"holidays":10,"time_off":25}}"#,
        ),
    ] {
        let (parts, _) = request.body(()).unwrap().into_parts();
        for (origin, status) in [
            ("http://127.0.0.1:8090", StatusCode::FORBIDDEN),
            (ORIGIN, StatusCode::UNAUTHORIZED),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(parts.method.clone())
                        .uri(parts.uri.clone())
                        .header(header::ORIGIN, origin)
                        .header(header::CONTENT_TYPE, "application/json")
                        .header("X-Worthly-Request", "1")
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
    }
}
