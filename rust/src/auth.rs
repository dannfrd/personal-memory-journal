use axum::http::HeaderMap;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::time::{SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

use crate::config::AppConfig;

type HmacSha256 = Hmac<Sha256>;

pub const ADMIN_COOKIE_NAME: &str = "admin_token";
pub const ADMIN_COOKIE_MAX_AGE_SECONDS: u64 = 60 * 60 * 24 * 7;

#[derive(Debug, Serialize, Deserialize)]
struct AdminTokenPayload {
    email: String,
    exp: u64,
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn sign_token_payload(secret: &str, payload_b64: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .expect("HMAC accepts keys of any length");
    mac.update(payload_b64.as_bytes());
    let sig = mac.finalize().into_bytes();
    URL_SAFE_NO_PAD.encode(sig)
}

pub fn is_admin_credential_valid(config: &AppConfig, email: &str, password: &str) -> bool {
    let normalized_email = email.trim().to_lowercase();
    if normalized_email != config.admin_email {
        return false;
    }

    let expected_hash = match hex::decode(&config.admin_password_hash) {
        Ok(bytes) if bytes.len() == 32 => bytes,
        _ => return false,
    };

    let mut computed_hash = [0u8; 32];
    pbkdf2_hmac::<Sha256>(
        password.as_bytes(),
        config.admin_password_salt.as_bytes(),
        config.admin_password_iterations,
        &mut computed_hash,
    );

    computed_hash.ct_eq(expected_hash.as_slice()).into()
}

pub fn create_admin_token(config: &AppConfig) -> String {
    let payload = AdminTokenPayload {
        email: config.admin_email.clone(),
        exp: now_millis().saturating_add(ADMIN_COOKIE_MAX_AGE_SECONDS * 1000),
    };
    let json = serde_json::to_string(&payload).expect("serializing AdminTokenPayload cannot fail");
    let payload_b64 = URL_SAFE_NO_PAD.encode(json.as_bytes());
    let signature = sign_token_payload(&config.admin_token_secret, &payload_b64);
    format!("{payload_b64}.{signature}")
}

pub fn verify_admin_token(config: &AppConfig, token: Option<&str>) -> bool {
    let Some(token) = token else {
        return false;
    };

    let mut parts = token.split('.');
    let (Some(payload_b64), Some(signature), None) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };

    if payload_b64.is_empty() || signature.is_empty() {
        return false;
    }

    let expected_sig = sign_token_payload(&config.admin_token_secret, payload_b64);
    if signature.len() != expected_sig.len() {
        return false;
    }
    let sig_matches: bool = signature.as_bytes().ct_eq(expected_sig.as_bytes()).into();
    if !sig_matches {
        return false;
    }

    let decoded_bytes = match URL_SAFE_NO_PAD.decode(payload_b64) {
        Ok(b) => b,
        Err(_) => return false,
    };

    let payload: AdminTokenPayload = match serde_json::from_slice(&decoded_bytes) {
        Ok(p) => p,
        Err(_) => return false,
    };

    if payload.email != config.admin_email {
        return false;
    }

    payload.exp > now_millis()
}

pub fn extract_cookie_value(headers: &HeaderMap, cookie_name: &str) -> Option<String> {
    for value in headers.get_all(axum::http::header::COOKIE) {
        if let Ok(raw) = value.to_str() {
            for part in raw.split(';') {
                let trimmed = part.trim();
                if let Some((k, v)) = trimmed.split_once('=') {
                    if k.trim() == cookie_name {
                        return Some(v.trim().to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn is_admin_authenticated(config: &AppConfig, headers: &HeaderMap) -> bool {
    let token = extract_cookie_value(headers, ADMIN_COOKIE_NAME);
    verify_admin_token(config, token.as_deref())
}

pub fn build_admin_set_cookie(config: &AppConfig, token: &str) -> String {
    let secure = if config.secure_cookie { "; Secure" } else { "" };
    format!(
        "{ADMIN_COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={ADMIN_COOKIE_MAX_AGE_SECONDS}{secure}"
    )
}

pub fn build_admin_clear_cookie(config: &AppConfig) -> String {
    let secure = if config.secure_cookie { "; Secure" } else { "" };
    format!(
        "{ADMIN_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{secure}"
    )
}

#[derive(Debug, Deserialize)]
struct TurnstileVerifyResponse {
    success: bool,
    #[serde(default, rename = "error-codes")]
    error_codes: Vec<String>,
}

fn is_private_or_local_ip(ip: &str) -> bool {
    ip.is_empty()
        || ip == "127.0.0.1"
        || ip == "::1"
        || ip.starts_with("10.")
        || ip.starts_with("192.168.")
        || ip.starts_with("172.16.")
        || ip.starts_with("172.17.")
        || ip.starts_with("172.18.")
        || ip.starts_with("172.19.")
        || ip.starts_with("172.2")
        || ip.starts_with("172.30.")
        || ip.starts_with("172.31.")
}

pub async fn verify_turnstile(
    client: &reqwest::Client,
    secret_key: &str,
    token: &str,
    client_ip: &str,
) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("Silakan selesaikan verifikasi Cloudflare terlebih dahulu.".to_string());
    }

    let mut params = vec![("secret", secret_key), ("response", token)];
    if !is_private_or_local_ip(client_ip) {
        params.push(("remoteip", client_ip));
    }

    let response = client
        .post("https://challenges.cloudflare.com/turnstile/v0/siteverify")
        .form(&params)
        .send()
        .await
        .map_err(|_| "Terjadi kesalahan sistem saat memverifikasi keamanan.".to_string())?;

    if !response.status().is_success() {
        return Err("Gagal terhubung ke server Cloudflare. Silakan coba lagi.".to_string());
    }

    let body: TurnstileVerifyResponse = response
        .json()
        .await
        .map_err(|_| "Terjadi kesalahan sistem saat memverifikasi keamanan.".to_string())?;

    if body.success {
        return Ok(());
    }

    if body.error_codes.iter().any(|c| c == "timeout-or-duplicate") {
        return Err("Verifikasi keamanan telah kedaluwarsa. Silakan verifikasi ulang.".to_string());
    }
    if body
        .error_codes
        .iter()
        .any(|c| c == "invalid-input-secret" || c == "missing-input-secret")
    {
        return Err("Konfigurasi Turnstile Secret Key di server tidak valid.".to_string());
    }
    if body
        .error_codes
        .iter()
        .any(|c| c == "invalid-input-response")
    {
        return Err("Token verifikasi tidak valid. Silakan coba lagi.".to_string());
    }

    Err("Verifikasi keamanan gagal. Silakan coba lagi.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_config() -> AppConfig {
        AppConfig {
            host: "127.0.0.1".into(),
            port: 3000,
            database_url: "postgres://localhost/test".into(),
            db_pool_size: 5,
            upload_dir: PathBuf::from("public/uploads"),
            fallback_upload_dir: PathBuf::from("public/uploads"),
            public_dir: PathBuf::from("public"),
            static_dir: PathBuf::from("static"),
            public_upload_base_url: String::new(),
            upload_api_token: String::new(),
            internal_api_secret: String::new(),
            api_cache_ttl_ms: 30_000,
            turnstile_site_key: crate::config::DEFAULT_TEST_TURNSTILE_SITE_KEY.into(),
            turnstile_secret_key: crate::config::DEFAULT_TEST_TURNSTILE_SECRET_KEY.into(),
            admin_email: crate::config::DEFAULT_ADMIN_EMAIL.into(),
            admin_password_salt: crate::config::DEFAULT_ADMIN_PASSWORD_SALT.into(),
            admin_password_iterations: crate::config::DEFAULT_ADMIN_PASSWORD_ITERATIONS,
            admin_password_hash: crate::config::DEFAULT_ADMIN_PASSWORD_HASH.into(),
            admin_token_secret: crate::config::DEFAULT_ADMIN_TOKEN_SECRET.into(),
            secure_cookie: false,
        }
    }

    #[test]
    fn token_roundtrip_and_tamper_rejection() {
        let cfg = test_config();
        let token = create_admin_token(&cfg);
        assert!(verify_admin_token(&cfg, Some(&token)));

        let tampered = format!("{token}x");
        assert!(!verify_admin_token(&cfg, Some(&tampered)));
        assert!(!verify_admin_token(&cfg, None));
    }

    #[test]
    fn rejects_invalid_credentials() {
        let cfg = test_config();
        assert!(!is_admin_credential_valid(&cfg, "wrong@gmail.com", "secret"));
        assert!(!is_admin_credential_valid(&cfg, "lovelog@gmail.com", "wrong-password"));
    }
}
