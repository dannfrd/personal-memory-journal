use axum::{
    body::Bytes,
    extract::{Multipart, Path as AxumPath, State},
    http::{header, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use rand::Rng;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::fs;

use crate::auth::is_admin_authenticated;
use crate::state::AppState;

pub const MAX_UPLOAD_SIZE_BYTES: usize = 25 * 1024 * 1024;

pub fn sanitize_filename(input: &str) -> String {
    let base = Path::new(input)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    base.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
        .collect()
}

pub fn infer_mime_from_filename(filename: &str) -> &'static str {
    let lower = filename.to_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".avif") {
        "image/avif"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else {
        "application/octet-stream"
    }
}

pub fn normalize_upload_mime(content_type: Option<&str>, filename: Option<&str>) -> String {
    let raw = content_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();

    match raw.as_str() {
        "image/jpg" | "image/pjpeg" | "image/jfif" => "image/jpeg".to_string(),
        "" | "application/octet-stream" => filename
            .map(infer_mime_from_filename)
            .filter(|m| *m != "application/octet-stream")
            .unwrap_or("")
            .to_string(),
        other => other.to_string(),
    }
}

pub fn is_allowed_image_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/jpeg" | "image/jpg" | "image/png" | "image/webp" | "image/avif" | "image/gif"
    )
}

fn generate_unique_filename(safe_name: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let rand_num: u32 = rand::thread_rng().gen_range(0..1_000_000_000);
    format!("{millis}-{rand_num}-{safe_name}")
}

fn encode_url_segment(segment: &str) -> String {
    utf8_percent_encode(segment, NON_ALPHANUMERIC)
        .to_string()
        .replace("%2D", "-")
        .replace("%2E", ".")
        .replace("%5F", "_")
}

fn build_upload_public_url(base_url: &str, filename: &str) -> String {
    let encoded = encode_url_segment(filename);
    if base_url.is_empty() {
        format!("/uploads/{encoded}")
    } else {
        format!("{base_url}/uploads/{encoded}")
    }
}

fn resolve_safe_path(dir: &Path, safe_name: &str) -> Option<PathBuf> {
    if safe_name.is_empty() || safe_name.contains("..") || safe_name.contains('/') || safe_name.contains('\\') {
        return None;
    }
    Some(dir.join(safe_name))
}

/// Admin multipart upload endpoint: POST /api/upload
pub async fn handle_multipart_upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    if !is_admin_authenticated(&state.config, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Unauthorized" })),
        )
            .into_response();
    }

    let mut file_bytes: Option<Vec<u8>> = None;
    let mut file_name: Option<String> = None;
    let mut content_type: Option<String> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() != Some("file") {
            continue;
        }
        file_name = field.file_name().map(|s| s.to_string());
        content_type = field.content_type().map(|s| s.to_string());
        match field.bytes().await {
            Ok(bytes) => {
                if bytes.len() > MAX_UPLOAD_SIZE_BYTES {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({
                            "success": false,
                            "error": "File too large. Maximum size is 25 MB."
                        })),
                    )
                        .into_response();
                }
                file_bytes = Some(bytes.to_vec());
            }
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "success": false, "error": format!("Failed to read upload: {e}") })),
                )
                    .into_response();
            }
        }
        break;
    }

    let Some(bytes) = file_bytes else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "No file uploaded" })),
        )
            .into_response();
    };

    if bytes.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "No file uploaded" })),
        )
            .into_response();
    }

    let effective_mime = normalize_upload_mime(content_type.as_deref(), file_name.as_deref());
    if !is_allowed_image_mime(&effective_mime) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "success": false,
                "error": "Invalid file type. Only JPG/JPEG, PNG, WebP, AVIF, and GIF are allowed."
            })),
        )
            .into_response();
    }

    let safe_base = sanitize_filename(file_name.as_deref().unwrap_or("upload.webp"));
    if safe_base.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "Invalid filename." })),
        )
            .into_response();
    }

    let unique_name = generate_unique_filename(&safe_base);
    match write_upload_file(&state.config.upload_dir, &unique_name, &bytes).await {
        Ok(()) => {
            let url = build_upload_public_url(&state.config.public_upload_base_url, &unique_name);
            (
                StatusCode::OK,
                Json(json!({ "success": true, "url": url, "filename": unique_name })),
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": err })),
        )
            .into_response(),
    }
}

/// Legacy raw binary upload endpoint: POST /uploads (compatible with vps-api.cjs)
pub async fn handle_raw_upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !state.config.internal_api_secret.is_empty() {
        let incoming = headers
            .get("x-internal-secret")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if incoming != state.config.internal_api_secret {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "Forbidden: Invalid internal secret" })),
            )
                .into_response();
        }
    }

    if !state.config.upload_api_token.is_empty() {
        let incoming = headers
            .get("x-upload-token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if incoming != state.config.upload_api_token {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "Unauthorized upload request" })),
            )
                .into_response();
        }
    }

    let raw_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    let incoming_name = headers
        .get("x-file-name")
        .and_then(|v| v.to_str().ok());

    let mime = normalize_upload_mime(raw_type, incoming_name);
    if !is_allowed_image_mime(&mime) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Invalid file type" })),
        )
            .into_response();
    }

    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "No file uploaded" })),
        )
            .into_response();
    }
    if body.len() > MAX_UPLOAD_SIZE_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({ "error": "File too large. Maximum size is 25 MB." })),
        )
            .into_response();
    }

    let fallback_name = format!(
        "upload-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let safe_name = sanitize_filename(incoming_name.unwrap_or(&fallback_name));
    if safe_name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Invalid filename" })),
        )
            .into_response();
    }

    match write_upload_file(&state.config.upload_dir, &safe_name, &body).await {
        Ok(()) => {
            let url = build_upload_public_url(&state.config.public_upload_base_url, &safe_name);
            (
                StatusCode::CREATED,
                Json(json!({ "url": url, "filename": safe_name })),
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": err })),
        )
            .into_response(),
    }
}

async fn write_upload_file(upload_dir: &Path, safe_name: &str, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(upload_dir)
        .await
        .map_err(|e| format!("Cannot create upload directory: {e}"))?;

    let Some(target_path) = resolve_safe_path(upload_dir, safe_name) else {
        return Err("Invalid filename".to_string());
    };

    fs::write(&target_path, bytes)
        .await
        .map_err(|e| format!("Failed to save uploaded file: {e}"))?;

    Ok(())
}

/// Serve uploaded files safely with fallback from UPLOAD_DIR -> public/uploads/
pub async fn serve_upload(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    AxumPath(filename): AxumPath<String>,
) -> Response {
    let safe_name = sanitize_filename(&filename);
    if safe_name.is_empty() || safe_name != filename {
        // Still allow exact sanitized match if URL-decoded matched safe chars
        if safe_name.is_empty() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Invalid filename" })),
            )
                .into_response();
        }
    }

    let primary_path = resolve_safe_path(&state.config.upload_dir, &safe_name);
    let fallback_path = resolve_safe_path(&state.config.fallback_upload_dir, &safe_name);

    let file_path = match (&primary_path, &fallback_path) {
        (Some(p), _) if fs::metadata(p).await.is_ok() => p.clone(),
        (_, Some(f)) if fs::metadata(f).await.is_ok() => f.clone(),
        _ => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "File not found" })),
            )
                .into_response();
        }
    };

    let Ok(meta) = fs::metadata(&file_path).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "File not found" })),
        )
            .into_response();
    };

    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let etag = format!("W/\"{:x}-{:x}\"", meta.len(), mtime_ms);
    let mime = infer_mime_from_filename(&safe_name);

    if let Some(inm) = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
        if inm == etag {
            return Response::builder()
                .status(StatusCode::NOT_MODIFIED)
                .header(header::CONTENT_TYPE, mime)
                .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
                .header(header::ETAG, etag)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .body(axum::body::Body::empty())
                .unwrap();
        }
    }

    if method == Method::HEAD {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime)
            .header(header::CONTENT_LENGTH, meta.len())
            .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
            .header(header::ETAG, etag)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .body(axum::body::Body::empty())
            .unwrap();
    }

    match fs::read(&file_path).await {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime)
            .header(header::CONTENT_LENGTH, bytes.len())
            .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
            .header(header::ETAG, etag)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .body(axum::body::Body::from(bytes))
            .unwrap(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed to read file" })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_blocks_path_traversal() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("photo 1 (final).jpg"), "photo1final.jpg");
        assert_eq!(
            sanitize_filename("1774832674675-198114411-WhatsAppImage.jpeg"),
            "1774832674675-198114411-WhatsAppImage.jpeg"
        );
    }

    #[test]
    fn mime_normalization_and_validation() {
        assert_eq!(normalize_upload_mime(Some("image/jpg"), None), "image/jpeg");
        assert_eq!(
            normalize_upload_mime(Some("application/octet-stream"), Some("pic.webp")),
            "image/webp"
        );
        assert!(is_allowed_image_mime("image/webp"));
        assert!(!is_allowed_image_mime("application/x-sh"));
    }
}
