use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use scrapyard::{
    exchange,
    model::Config,
    store::Store,
    web::{self, WebState},
};
use tower::ServiceExt;
fn setup() -> (tempfile::TempDir, axum::Router) {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.db");
    Store::open(&db)
        .unwrap()
        .import(&exchange::decode(include_str!("../data/demo.json"), "json").unwrap())
        .unwrap();
    let app = web::router(WebState {
        db,
        config: Config::load(std::path::Path::new("config/scrapyard.toml")).unwrap(),
        csrf: "test-token".into(),
    });
    (dir, app)
}
#[tokio::test]
async fn index_is_rendered_and_local_htmx_served() {
    let (_d, app) = setup();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header("host", "localhost")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains("Yesterday&#39;s New Compute."));
    assert!(body.contains("Fixture / ATX"));
    assert!(body.contains("hx-post"));
    let js = app
        .oneshot(
            Request::builder()
                .uri("/static/htmx.min.js")
                .header("host", "localhost")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(js.status(), StatusCode::OK);
}
#[tokio::test]
async fn forms_reject_csrf_and_cross_origin() {
    for (token, origin) in [
        ("wrong", "http://localhost"),
        ("test-token", "https://attacker.example"),
    ] {
        let (_d, app) = setup();
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/action")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .header("host", "localhost")
                    .header("origin", origin)
                    .body(Body::from(format!(
                        "csrf={token}&action=plan&budget=400&workload=ci"
                    )))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
}
#[tokio::test]
async fn htmx_plan_and_history_persist() {
    let (dir, app) = setup();
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/action")
                .header("content-type", "application/x-www-form-urlencoded")
                .header("host", "localhost")
                .header("origin", "http://localhost")
                .header("hx-request", "true")
                .body(Body::from(
                    "csrf=test-token&action=plan&budget=400&workload=ci",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(body.starts_with("<main"));
    assert!(body.contains("Route 01"));
    assert!(
        !Store::open(dir.path().join("test.db"))
            .unwrap()
            .export()
            .unwrap()
            .builds
            .is_empty()
    );
}
#[tokio::test]
async fn invalid_form_has_visible_error_and_no_write() {
    let (dir, app) = setup();
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/action")
                .header("host", "localhost")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(
                    "csrf=test-token&action=offer&listing_id=prospect-cpu-6&price=-1",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let body = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains("Action rejected"));
    assert!(
        Store::open(dir.path().join("test.db"))
            .unwrap()
            .export()
            .unwrap()
            .offers
            .is_empty()
    );
}

#[tokio::test]
async fn rejects_untrusted_host_before_exposing_data() {
    let (_d, app) = setup();
    let r = app
        .oneshot(
            Request::builder()
                .uri("/")
                .header("host", "attacker.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}
