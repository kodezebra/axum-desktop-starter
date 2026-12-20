//! HTTP-level test: bootstrap (loopback) -> cookie login -> clinic
//! workflow -> role gate. Exercises the fashioned REST layer.

use app::api;
use app_core::{AppPaths, Services};
use axum::body::{Body, Bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use std::sync::Arc;
use tower::ServiceExt;

fn test_router() -> axum::Router {
    let dir = std::env::temp_dir().join(format!("droryx-api-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let paths = AppPaths::with_data_dir(dir).unwrap();
    let services = Arc::new(Services::in_memory());
    let host_id = paths.host_id().unwrap();
    let (events, _) = tokio::sync::broadcast::channel(256);
    let state = api::AppState {
        clinic: services.clinic.clone(),
        services,
        shutdown: tokio::sync::watch::channel(false).0,
        lan: false,
        lan_hostname: "droryx-test.local".into(),
        events,
        seq: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        paths,
        port: 8899,
        started: std::time::Instant::now(),
        local_mode: false,
        restart_exe: None,
        restart_args: vec![],
        host_id,
    };
    api::router(state)
}

fn req(
    method: &str,
    path: &str,
    cookie: Option<&str>,
    body: Option<serde_json::Value>,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "localhost:8899")
        .header("x-request-id", uuid::Uuid::new_v4().to_string());
    if let Some(c) = cookie {
        builder = builder.header("cookie", c);
    }
    let peer: std::net::SocketAddr = "127.0.0.1:4321".parse().unwrap();
    let mut request = match body {
        Some(v) => builder
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    request.extensions_mut().insert(ConnectInfo(peer));
    request
}

async fn body_json(resp: axum::http::Response<Body>) -> (StatusCode, serde_json::Value) {
    let status = resp.status();
    let bytes: Bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, value)
}

#[tokio::test]
async fn bootstrap_login_workflow_and_role_gate() {
    let router = test_router();

    // Open health.
    let (status, _) = body_json(
        router
            .clone()
            .oneshot(req("GET", "/api/v1/health", None, None))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Bootstrap first admin (loopback peer in test requests).
    let (status, _) = body_json(
        router
            .clone()
            .oneshot(req(
                "POST",
                "/api/v1/auth/bootstrap-admin",
                None,
                Some(serde_json::json!({
                    "username": "admin",
                    "credential": "adminpass1",
                    "role": "ADMIN"
                })),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Login: JSON token plus HttpOnly cookie.
    let resp = router
        .clone()
        .oneshot(req(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(serde_json::json!({ "username": "admin", "credential": "adminpass1" })),
        ))
        .await
        .unwrap();
    let cookie = resp
        .headers()
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    assert!(
        cookie.starts_with("session="),
        "expected session cookie: {cookie}"
    );
    let cookie_pair = cookie.split(';').next().unwrap().to_string();
    let (status, _) = body_json(resp).await;
    assert_eq!(status, StatusCode::OK);

    // Unauthenticated product route is refused.
    let (status, _) = body_json(
        router
            .clone()
            .oneshot(req("GET", "/api/v1/patients", None, None))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Create + list a patient with the cookie.
    let (status, patient) = body_json(
        router
            .clone()
            .oneshot(req(
                "POST",
                "/api/v1/patients",
                Some(&cookie_pair),
                Some(serde_json::json!({
                    "first_name": "Amina",
                    "last_name": "Nakato",
                    "sex": "F"
                })),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "patient: {patient}");
    assert!(patient["patient_number"]
        .as_str()
        .unwrap()
        .starts_with("PT-"));

    // Nurse user: PIN login, queue allowed, patients denied by role gate.
    let (status, _) = body_json(
        router
            .clone()
            .oneshot(req(
                "POST",
                "/api/v1/users",
                Some(&cookie_pair),
                Some(serde_json::json!({
                    "username": "nurse1",
                    "credential": "1234",
                    "role": "NURSE"
                })),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let resp = router
        .clone()
        .oneshot(req(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(serde_json::json!({ "username": "nurse1", "credential": "1234" })),
        ))
        .await
        .unwrap();
    let nurse_cookie = resp
        .headers()
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let nurse_pair = nurse_cookie.split(';').next().unwrap().to_string();

    // Admin-created credentials must be changed at first login; until
    // then every other route is refused (patients also role-denied).
    let (status, _) = body_json(
        router
            .clone()
            .oneshot(req("GET", "/api/v1/patients", Some(&nurse_pair), None))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = body_json(
        router
            .clone()
            .oneshot(req(
                "POST",
                "/api/v1/auth/change-credential",
                Some(&nurse_pair),
                Some(serde_json::json!({ "current": "1234", "new_credential": "5678" })),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = body_json(
        router
            .clone()
            .oneshot(req("GET", "/api/v1/queue", Some(&nurse_pair), None))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "queue body: {body}");

    // Archive (admin session; NURSE has no patients workspace):
    // hidden from lists, still fetchable;
    // restore brings the patient back. Records are never deleted.
    let patient_id = patient["id"].as_str().unwrap();
    let (status, body) = body_json(
        router
            .clone()
            .oneshot(req(
                "POST",
                &format!("/api/v1/patients/{patient_id}/archive"),
                Some(&cookie_pair),
                Some(serde_json::json!({})),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "archive body: {body}");
    assert!(!body["archived_at"].is_null(), "archived_at: {body}");

    let (status, body) = body_json(
        router
            .clone()
            .oneshot(req("GET", "/api/v1/patients", Some(&cookie_pair), None))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().unwrap().len(), 0, "archived hidden: {body}");

    let (status, _) = body_json(
        router
            .clone()
            .oneshot(req(
                "POST",
                &format!("/api/v1/patients/{patient_id}/restore"),
                Some(&cookie_pair),
                Some(serde_json::json!({})),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}
