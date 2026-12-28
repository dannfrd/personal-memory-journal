use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use http_body_util::BodyExt;
use lovelog::{
    auth::{create_admin_token, ADMIN_COOKIE_NAME},
    build_app,
    config::{
        AppConfig, DEFAULT_ADMIN_EMAIL, DEFAULT_ADMIN_PASSWORD_HASH,
        DEFAULT_ADMIN_PASSWORD_ITERATIONS, DEFAULT_ADMIN_PASSWORD_SALT, DEFAULT_ADMIN_TOKEN_SECRET,
        DEFAULT_TEST_TURNSTILE_SECRET_KEY, DEFAULT_TEST_TURNSTILE_SITE_KEY,
    },
    state::AppState,
};
use std::path::PathBuf;
use tower::ServiceExt;

fn test_app(upload_dir: PathBuf) -> (axum::Router, AppConfig) {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config = AppConfig {
        host: "127.0.0.1".into(),
        port: 3000,
        database_url: "postgres://postgres:postgres@127.0.0.1:5432/journal".into(),
        db_pool_size: 4,
        upload_dir,
        fallback_upload_dir: manifest_dir.join("public").join("uploads"),
        public_dir: manifest_dir.join("public"),
        static_dir: manifest_dir.join("static"),
        public_upload_base_url: String::new(),
        upload_api_token: String::new(),
        internal_api_secret: String::new(),
        api_cache_ttl_ms: 30_000,
        turnstile_site_key: DEFAULT_TEST_TURNSTILE_SITE_KEY.into(),
        turnstile_secret_key: DEFAULT_TEST_TURNSTILE_SECRET_KEY.into(),
        admin_email: DEFAULT_ADMIN_EMAIL.into(),
        admin_password_salt: DEFAULT_ADMIN_PASSWORD_SALT.into(),
        admin_password_iterations: DEFAULT_ADMIN_PASSWORD_ITERATIONS,
        admin_password_hash: DEFAULT_ADMIN_PASSWORD_HASH.into(),
        admin_token_secret: DEFAULT_ADMIN_TOKEN_SECRET.into(),
        secure_cookie: false,
    };
    let app = build_app(AppState::new(config.clone(), None));
    (app, config)
}

#[tokio::test]
async fn health_endpoint_and_security_headers() {
    let temp_dir = std::env::temp_dir().join(format!("lovelog-test-{}", uuid::Uuid::new_v4()));
    let (app, _) = test_app(temp_dir);

    let response = app
        .oneshot(Request::builder().uri("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::X_FRAME_OPTIONS).unwrap(),
        "SAMEORIGIN"
    );
    assert_eq!(
        response
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .unwrap(),
        "nosniff"
    );

    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["runtime"], "rust");
}

#[tokio::test]
async fn admin_routes_redirect_when_unauthenticated_and_render_login() {
    let temp_dir = std::env::temp_dir().join(format!("lovelog-test-{}", uuid::Uuid::new_v4()));
    let (app, _) = test_app(temp_dir.clone());

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/admin/posts")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(res.headers().get(header::LOCATION).unwrap(), "/admin/login");

    let login_res = app
        .oneshot(
            Request::builder()
                .uri("/admin/login")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_res.status(), StatusCode::OK);
    let html = String::from_utf8(
        login_res
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("Curator Studio"));
    assert!(html.contains("turnstile-container"));
}

#[tokio::test]
async fn upload_auth_and_serving_with_fallback_and_etag() {
    let temp_dir = std::env::temp_dir().join(format!("lovelog-test-{}", uuid::Uuid::new_v4()));
    let (app, config) = test_app(temp_dir.clone());

    // 1. Unauthenticated upload rejected with 401
    let boundary = "----LovelogBoundary";
    let multipart_body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"test.webp\"\r\nContent-Type: image/webp\r\n\r\nRIFFDATA\r\n--{boundary}--\r\n"
    );

    let unauth_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/upload")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(multipart_body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_res.status(), StatusCode::UNAUTHORIZED);

    // 2. Authenticated upload succeeds and writes to UPLOAD_DIR
    let token = create_admin_token(&config);
    let upload_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/upload")
                .header(header::COOKIE, format!("{ADMIN_COOKIE_NAME}={token}"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(multipart_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(upload_res.status(), StatusCode::OK);
    let body_bytes = upload_res.into_body().collect().await.unwrap().to_bytes();
    let payload: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(payload["success"], true);
    let uploaded_url = payload["url"].as_str().unwrap().to_string();
    assert!(uploaded_url.starts_with("/uploads/"));

    // 3. Serving newly uploaded file returns immutable cache + ETag + 304
    let get_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&uploaded_url)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_res.status(), StatusCode::OK);
    let etag = get_res
        .headers()
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    let not_mod = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&uploaded_url)
                .header(header::IF_NONE_MATCH, etag)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(not_mod.status(), StatusCode::NOT_MODIFIED);

    // 4. Existing tracked image in public/uploads/ is still served via fallback even when UPLOAD_DIR is empty/separate
    let existing_res = app
        .oneshot(
            Request::builder()
                .uri("/uploads/1778212837769-841647625-Gunung.jpeg")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(existing_res.status(), StatusCode::OK);
    assert_eq!(
        existing_res.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/jpeg"
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
}
