use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::Deserialize;
use serde_json::json;
use sha1::{Digest, Sha1};

use crate::auth::{
    build_admin_clear_cookie, build_admin_set_cookie, create_admin_token, is_admin_authenticated,
    is_admin_credential_valid, verify_turnstile,
};
use crate::models::{CommentPayload, LikePayload, LoginPayload, MemoryMutationPayload};
use crate::rate_limit::extract_client_ip;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct PaginationQuery {
    pub page: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionQuery {
    #[serde(alias = "session_identifier")]
    pub session_identifier: Option<String>,
}

fn parse_pagination(q: &PaginationQuery) -> (i64, i64, i64) {
    let page = q.page.filter(|&p| p > 0).unwrap_or(1);
    let limit = q.limit.filter(|&l| l > 0).unwrap_or(100).min(200);
    let offset = (page - 1) * limit;
    (page, limit, offset)
}

fn compute_etag(body: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(body);
    let digest = hasher.finalize();
    format!("\"{}\"", URL_SAFE_NO_PAD.encode(digest))
}

fn cached_json_response(
    headers: &HeaderMap,
    status: StatusCode,
    raw_json: String,
    cache_control: &'static str,
) -> Response {
    let etag = compute_etag(raw_json.as_bytes());
    if let Some(inm) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    {
        if inm == etag {
            return Response::builder()
                .status(StatusCode::NOT_MODIFIED)
                .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
                .header(header::CACHE_CONTROL, cache_control)
                .header(header::ETAG, etag)
                .header(header::VARY, "Accept-Encoding")
                .body(axum::body::Body::empty())
                .unwrap();
        }
    }

    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::ETAG, etag)
        .header(header::VARY, "Accept-Encoding")
        .body(axum::body::Body::from(raw_json))
        .unwrap()
}

fn check_admin_or_internal(state: &AppState, headers: &HeaderMap) -> bool {
    if is_admin_authenticated(&state.config, headers) {
        return true;
    }
    if !state.config.internal_api_secret.is_empty() {
        let incoming = headers
            .get("x-internal-secret")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if incoming == state.config.internal_api_secret {
            return true;
        }
    }
    false
}

pub async fn health(State(state): State<AppState>, method: Method) -> Response {
    if method == Method::HEAD {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::CACHE_CONTROL, "no-store")
            .body(axum::body::Body::empty())
            .unwrap();
    }

    let db_ok = match &state.repo {
        Some(repo) => repo.ping().await.is_ok(),
        None => false,
    };

    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "status": "ok",
            "runtime": "rust",
            "dbConnected": db_ok,
            "uptimeSeconds": state.started_at.elapsed().as_secs(),
            "cacheEntries": state.cache.len(),
        })),
    )
        .into_response()
}

pub async fn api_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<LoginPayload>,
) -> Response {
    let client_ip = extract_client_ip(&headers);

    if let Err(err_msg) = verify_turnstile(
        &state.http_client,
        &state.config.turnstile_secret_key,
        &payload.turnstile_token,
        &client_ip,
    )
    .await
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": err_msg })),
        )
            .into_response();
    }

    if !is_admin_credential_valid(&state.config, &payload.email, &payload.password) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Email atau password salah." })),
        )
            .into_response();
    }

    let token = create_admin_token(&state.config);
    let set_cookie = build_admin_set_cookie(&state.config, &token);

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::SET_COOKIE, set_cookie)
        .header(header::CACHE_CONTROL, "private, no-store")
        .body(axum::body::Body::from(
            json!({ "success": true }).to_string(),
        ))
        .unwrap()
}

pub async fn api_logout(State(state): State<AppState>) -> Response {
    let clear_cookie = build_admin_clear_cookie(&state.config);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::SET_COOKIE, clear_cookie)
        .header(header::CACHE_CONTROL, "private, no-store")
        .body(axum::body::Body::from(
            json!({ "success": true }).to_string(),
        ))
        .unwrap()
}

pub async fn list_memories(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<PaginationQuery>,
) -> Response {
    let (page, limit, offset) = parse_pagination(&q);
    let cache_key = format!("memories:list:{page}:{limit}");
    if let Some(cached) = state.cache.get(&cache_key) {
        return cached_json_response(
            &headers,
            StatusCode::OK,
            cached,
            "public, max-age=15, stale-while-revalidate=60",
        );
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": msg }))).into_response()
        }
    };

    match repo.list_memories(limit, offset).await {
        Ok(memories) => {
            let raw = serde_json::to_string(&memories).unwrap_or_else(|_| "[]".to_string());
            state.cache.set(cache_key, raw.clone());
            cached_json_response(
                &headers,
                StatusCode::OK,
                raw,
                "public, max-age=15, stale-while-revalidate=60",
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn get_memory(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id_or_slug): AxumPath<String>,
) -> Response {
    let normalized = id_or_slug.to_lowercase();
    let cache_key = format!("memories:detail:{normalized}");
    if let Some(cached) = state.cache.get(&cache_key) {
        return cached_json_response(
            &headers,
            StatusCode::OK,
            cached,
            "public, max-age=15, stale-while-revalidate=60",
        );
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": msg }))).into_response()
        }
    };

    match repo.get_memory_by_id_or_slug(&id_or_slug).await {
        Ok(Some(memory)) => {
            let raw = serde_json::to_string(&memory).unwrap_or_else(|_| "{}".to_string());
            state.cache.set(cache_key, raw.clone());
            state
                .cache
                .set(format!("memories:detail:{}", memory.id), raw.clone());
            state
                .cache
                .set(format!("memories:detail:{}", memory.slug()), raw.clone());
            cached_json_response(
                &headers,
                StatusCode::OK,
                raw,
                "public, max-age=15, stale-while-revalidate=60",
            )
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Memory not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn create_memory(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<MemoryMutationPayload>,
) -> Response {
    if !check_admin_or_internal(&state, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Unauthorized" })),
        )
            .into_response();
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": msg })),
            )
                .into_response()
        }
    };

    match repo.create_memory(&payload).await {
        Ok(id) => {
            state.cache.invalidate("memories:");
            (
                StatusCode::CREATED,
                Json(json!({ "success": true, "id": id, "postId": id })),
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": err })),
        )
            .into_response(),
    }
}

pub async fn update_memory(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<MemoryMutationPayload>,
) -> Response {
    if !check_admin_or_internal(&state, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Unauthorized" })),
        )
            .into_response();
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": msg })),
            )
                .into_response()
        }
    };

    match repo.update_memory(&id, &payload).await {
        Ok(true) => {
            state.cache.invalidate("memories:detail:");
            (
                StatusCode::OK,
                Json(json!({ "success": true, "id": id, "postId": id })),
            )
                .into_response()
        }
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "error": "Memory not found" })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": err })),
        )
            .into_response(),
    }
}

pub async fn delete_memory(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !check_admin_or_internal(&state, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Unauthorized" })),
        )
            .into_response();
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": msg })),
            )
                .into_response()
        }
    };

    match repo.delete_memory(&id).await {
        Ok(true) => {
            state.cache.invalidate("memories:detail:");
            (StatusCode::OK, Json(json!({ "success": true }))).into_response()
        }
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "error": "Memory not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn add_like(
    State(state): State<AppState>,
    AxumPath(post_id): AxumPath<String>,
    Json(payload): Json<LikePayload>,
) -> Response {
    let session = payload.session_identifier.trim();
    if session.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "sessionIdentifier is required" })),
        )
            .into_response();
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": msg })),
            )
                .into_response()
        }
    };

    match repo.add_like(&post_id, session).await {
        Ok(()) => {
            state.cache.invalidate("memories:detail:");
            (StatusCode::OK, Json(json!({ "success": true }))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn remove_like(
    State(state): State<AppState>,
    AxumPath(post_id): AxumPath<String>,
    Query(q): Query<SessionQuery>,
) -> Response {
    let session = q.session_identifier.unwrap_or_default();
    let session = session.trim();
    if session.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "sessionIdentifier is required" })),
        )
            .into_response();
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": msg })),
            )
                .into_response()
        }
    };

    match repo.remove_like(&post_id, session).await {
        Ok(()) => {
            state.cache.invalidate("memories:detail:");
            (StatusCode::OK, Json(json!({ "success": true }))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn like_status(
    State(state): State<AppState>,
    AxumPath(post_id): AxumPath<String>,
    Query(q): Query<SessionQuery>,
) -> Response {
    let session = q.session_identifier.unwrap_or_default();
    let session = session.trim();
    if session.is_empty() {
        return (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "private, no-store")],
            Json(json!({ "hasLiked": false })),
        )
            .into_response();
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(_) => {
            return (
                StatusCode::OK,
                [(header::CACHE_CONTROL, "private, no-store")],
                Json(json!({ "hasLiked": false })),
            )
                .into_response()
        }
    };

    let has_liked = repo.has_liked(&post_id, session).await.unwrap_or(false);
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(json!({ "hasLiked": has_liked })),
    )
        .into_response()
}

pub async fn list_comments(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(post_id): AxumPath<String>,
    Query(q): Query<PaginationQuery>,
) -> Response {
    let (page, limit, offset) = parse_pagination(&q);
    let cache_key = format!("comments:post:{post_id}:{page}:{limit}");
    if let Some(cached) = state.cache.get(&cache_key) {
        return cached_json_response(
            &headers,
            StatusCode::OK,
            cached,
            "public, max-age=10, stale-while-revalidate=30",
        );
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": msg }))).into_response()
        }
    };

    match repo.list_comments(&post_id, limit, offset).await {
        Ok(comments) => {
            let raw = serde_json::to_string(&comments).unwrap_or_else(|_| "[]".to_string());
            state.cache.set(cache_key, raw.clone());
            cached_json_response(
                &headers,
                StatusCode::OK,
                raw,
                "public, max-age=10, stale-while-revalidate=30",
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn create_comment(
    State(state): State<AppState>,
    AxumPath(post_id): AxumPath<String>,
    Json(payload): Json<CommentPayload>,
) -> Response {
    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": msg })),
            )
                .into_response()
        }
    };

    match repo
        .create_comment(
            &post_id,
            &payload.username,
            &payload.content,
            payload.parent_id.as_deref(),
        )
        .await
    {
        Ok(comment) => {
            state.cache.invalidate(&format!("comments:post:{post_id}"));
            state.cache.invalidate("memories:detail:");
            state.cache.invalidate("admin:comments");
            (StatusCode::CREATED, Json(comment)).into_response()
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": err })),
        )
            .into_response(),
    }
}

pub async fn delete_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(comment_id): AxumPath<String>,
) -> Response {
    if !check_admin_or_internal(&state, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Unauthorized" })),
        )
            .into_response();
    }

    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": msg })),
            )
                .into_response()
        }
    };

    match repo.delete_comment(&comment_id).await {
        Ok(Some(post_id)) => {
            state.cache.invalidate(&format!("comments:post:{post_id}"));
            state.cache.invalidate("memories:detail:");
            state.cache.invalidate("admin:comments");
            (
                StatusCode::OK,
                Json(json!({ "success": true, "postId": post_id })),
            )
                .into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "error": "Comment not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn list_admin_comments(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<PaginationQuery>,
) -> Response {
    if !check_admin_or_internal(&state, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Unauthorized" })),
        )
            .into_response();
    }

    let (_, limit, offset) = parse_pagination(&q);
    let repo = match state.require_repo() {
        Ok(r) => r,
        Err(msg) => {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": msg }))).into_response()
        }
    };

    match repo.list_admin_comments(limit, offset).await {
        Ok(comments) => (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "private, no-store")],
            Json(comments),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}
