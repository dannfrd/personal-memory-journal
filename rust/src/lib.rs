pub mod auth;
pub mod cache;
pub mod config;
pub mod db;
pub mod handlers;
pub mod models;
pub mod rate_limit;
pub mod state;
pub mod uploads;

use axum::{
    extract::DefaultBodyLimit,
    http::Method,
    middleware,
    routing::{delete, get, post},
    Router,
};
use tower_http::{
    compression::CompressionLayer,
    cors::{Any, CorsLayer},
    services::{ServeDir, ServeFile},
};

use crate::handlers::{api, pages};
use crate::rate_limit::{rate_limit_and_security_headers, RateLimiter};
use crate::state::AppState;
use crate::uploads::{handle_multipart_upload, handle_raw_upload, serve_upload, MAX_UPLOAD_SIZE_BYTES};

pub fn build_app(state: AppState) -> Router {
    let limiter = RateLimiter::default();
    let static_dir = state.config.static_dir.clone();
    let audio_dir = state.config.public_dir.join("audio");
    let logo_file = state.config.public_dir.join("logo-lovelog.png");
    let favicon_file = state
        .config
        .public_dir
        .parent()
        .map(|p| p.join("app").join("favicon.ico"))
        .unwrap_or_else(|| state.config.public_dir.join("favicon.ico"));
    let icon_file = state
        .config
        .public_dir
        .parent()
        .map(|p| p.join("app").join("icon.png"))
        .unwrap_or_else(|| state.config.public_dir.join("icon.png"));

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::HEAD,
            Method::OPTIONS,
        ])
        .allow_headers(Any);

    Router::new()
        // ── SSR Pages ───────────────────────────────────────────────────────
        .route("/", get(pages::home_page))
        .route("/memories/{id}", get(pages::memory_detail_page))
        .route("/admin", get(pages::admin_index_page))
        .route("/admin/login", get(pages::admin_login_page))
        .route("/admin/posts", get(pages::admin_posts_page))
        .route("/admin/posts/new", get(pages::admin_new_post_page))
        .route("/admin/posts/{id}/edit", get(pages::admin_edit_post_page))
        .route("/admin/comments", get(pages::admin_comments_page))
        // ── Health ──────────────────────────────────────────────────────────
        .route("/health", get(api::health).head(api::health))
        // ── Uploads (Safe UPLOAD_DIR + fallback to public/uploads) ──────────
        .route("/api/upload", post(handle_multipart_upload))
        .route("/uploads", post(handle_raw_upload))
        .route("/uploads/{filename}", get(serve_upload).head(serve_upload))
        // ── Auth API ────────────────────────────────────────────────────────
        .route("/api/auth/login", post(api::api_login))
        .route("/api/auth/logout", post(api::api_logout))
        // ── Unified JSON API (/api/*) ───────────────────────────────────────
        .route("/api/memories", get(api::list_memories).post(api::create_memory))
        .route(
            "/api/memories/{id}",
            get(api::get_memory)
                .put(api::update_memory)
                .delete(api::delete_memory),
        )
        .route(
            "/api/memories/{id}/likes",
            post(api::add_like).delete(api::remove_like),
        )
        .route("/api/memories/{id}/likes/status", get(api::like_status))
        .route(
            "/api/memories/{id}/comments",
            get(api::list_comments).post(api::create_comment),
        )
        .route("/api/comments/{id}", delete(api::delete_comment))
        .route("/api/admin/comments", get(api::list_admin_comments))
        // ── Legacy API compatibility routes (from vps-api.cjs) ──────────────
        .route("/memories", get(api::list_memories).post(api::create_memory))
        .route(
            "/memories/{id}/likes",
            post(api::add_like).delete(api::remove_like),
        )
        .route("/memories/{id}/likes/status", get(api::like_status))
        .route(
            "/memories/{id}/comments",
            get(api::list_comments).post(api::create_comment),
        )
        .route("/comments/{id}", delete(api::delete_comment))
        // ── Static Assets ───────────────────────────────────────────────────
        .nest_service("/static", ServeDir::new(static_dir))
        .nest_service("/audio", ServeDir::new(audio_dir))
        .route_service("/logo-lovelog.png", ServeFile::new(logo_file))
        .route_service("/favicon.ico", ServeFile::new(favicon_file))
        .route_service("/icon.png", ServeFile::new(icon_file))
        .fallback(pages::not_found_handler)
        .with_state(state)
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_SIZE_BYTES + 1024 * 1024))
        .layer(middleware::from_fn_with_state(
            limiter,
            rate_limit_and_security_headers,
        ))
        .layer(CompressionLayer::new())
        .layer(cors)
}
