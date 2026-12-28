use axum::{
    body::Body,
    extract::Request,
    http::{header, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_TRACKED_IPS: usize = 2_000;
const RATE_LIMIT_MAX_REQUESTS: u32 = 120;
const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);

struct IpWindow {
    count: u32,
    window_start: Instant,
}

#[derive(Clone, Default)]
pub struct RateLimiter {
    inner: Arc<Mutex<HashMap<String, IpWindow>>>,
}

impl RateLimiter {
    pub fn check_and_increment(&self, ip: &str) -> bool {
        let Ok(mut map) = self.inner.lock() else {
            return true;
        };
        let now = Instant::now();

        if let Some(entry) = map.get_mut(ip) {
            if now.duration_since(entry.window_start) > RATE_LIMIT_WINDOW {
                entry.count = 1;
                entry.window_start = now;
                return true;
            }
            entry.count += 1;
            return entry.count <= RATE_LIMIT_MAX_REQUESTS;
        }

        if map.len() >= MAX_TRACKED_IPS {
            map.retain(|_, v| now.duration_since(v.window_start) <= RATE_LIMIT_WINDOW);
            if map.len() >= MAX_TRACKED_IPS {
                if let Some(oldest) = map
                    .iter()
                    .min_by_key(|(_, v)| v.window_start)
                    .map(|(k, _)| k.clone())
                {
                    map.remove(&oldest);
                }
            }
        }

        map.insert(
            ip.to_string(),
            IpWindow {
                count: 1,
                window_start: now,
            },
        );
        true
    }
}

pub fn extract_client_ip(headers: &axum::http::HeaderMap) -> String {
    if let Some(v) = headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()) {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(v) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = v.split(',').next() {
            let trimmed = first.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    if let Some(v) = headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    "127.0.0.1".to_string()
}

fn is_static_asset_path(path: &str) -> bool {
    path.starts_with("/static/")
        || path.starts_with("/uploads/")
        || path.starts_with("/audio/")
        || path == "/favicon.ico"
        || path == "/icon.png"
        || path == "/logo-lovelog.png"
        || path == "/health"
}

pub async fn rate_limit_and_security_headers(
    limiter: axum::extract::State<RateLimiter>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let path = request.uri().path().to_string();

    if !is_static_asset_path(&path) {
        let ip = extract_client_ip(request.headers());
        if !limiter.check_and_increment(&ip) {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({
                    "error": "Too Many Requests - Terdeteksi aktivitas mencurigakan"
                })),
            )
                .into_response();
        }
    }

    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    headers.insert(
        header::HeaderName::from_static("x-dns-prefetch-control"),
        HeaderValue::from_static("on"),
    );
    headers.insert(
        header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=63072000; includeSubDomains; preload"),
    );
    headers.insert(
        header::HeaderName::from_static("x-xss-protection"),
        HeaderValue::from_static("1; mode=block"),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("SAMEORIGIN"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("origin-when-cross-origin"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; \
             script-src 'self' 'unsafe-inline' https://challenges.cloudflare.com https://static.cloudflareinsights.com; \
             frame-src 'self' https://challenges.cloudflare.com; \
             style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; \
             font-src 'self' data: https://fonts.gstatic.com; \
             img-src 'self' data: blob: https:; \
             connect-src 'self' https://challenges.cloudflare.com https://cloudflareinsights.com; \
             worker-src 'self' blob:",
        ),
    );

    if (path.starts_with("/admin") || path.starts_with("/api"))
        && !headers.contains_key(header::CACHE_CONTROL)
    {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-cache, no-store, must-revalidate"),
        );
    }

    response
}
