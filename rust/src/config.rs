use std::env;
use std::path::PathBuf;

pub const DEFAULT_ADMIN_EMAIL: &str = "lovelog@gmail.com";
pub const DEFAULT_ADMIN_PASSWORD_SALT: &str = "e2d439383be872db96c8f9cd992ab1e1";
pub const DEFAULT_ADMIN_PASSWORD_ITERATIONS: u32 = 210_000;
pub const DEFAULT_ADMIN_PASSWORD_HASH: &str =
    "6f0b22f9c68a6683d41142d6b3711ea034e7c9b02a58890e9dbe8c8624b9a1bf";
pub const DEFAULT_ADMIN_TOKEN_SECRET: &str =
    "36e4b3a6f57425008b5663ca72bab9e9c6950b869c82f63153932416b0a673c9";

pub const DEFAULT_TEST_TURNSTILE_SITE_KEY: &str = "1x00000000000000000000AA";
pub const DEFAULT_TEST_TURNSTILE_SECRET_KEY: &str = "1x0000000000000000000000000000000AA";

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub db_pool_size: u32,
    pub upload_dir: PathBuf,
    pub fallback_upload_dir: PathBuf,
    pub public_dir: PathBuf,
    pub static_dir: PathBuf,
    pub public_upload_base_url: String,
    pub upload_api_token: String,
    pub internal_api_secret: String,
    pub api_cache_ttl_ms: u64,
    pub turnstile_site_key: String,
    pub turnstile_secret_key: String,
    pub admin_email: String,
    pub admin_password_salt: String,
    pub admin_password_iterations: u32,
    pub admin_password_hash: String,
    pub admin_token_secret: String,
    pub secure_cookie: bool,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let fallback_upload_dir = cwd.join("public").join("uploads");
        let upload_dir = env::var("UPLOAD_DIR")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| fallback_upload_dir.clone());

        let database_url = env::var("DATABASE_URL")
            .map_err(|_| "DATABASE_URL is not set".to_string())?
            .trim()
            .to_string();

        if database_url.is_empty() {
            return Err("DATABASE_URL is empty".to_string());
        }

        let host = env::var("HOST")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "0.0.0.0".to_string());

        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.trim().parse::<u16>().ok())
            .unwrap_or(3000);

        let db_pool_size = env::var("DB_POOL_SIZE")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .filter(|&n| n > 0)
            .unwrap_or(10);

        let api_cache_ttl_ms = env::var("API_CACHE_TTL_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(30_000);

        let public_upload_base_url = env::var("PUBLIC_UPLOAD_BASE_URL")
            .ok()
            .map(|v| v.trim().trim_end_matches('/').to_string())
            .unwrap_or_default();

        let upload_api_token = env::var("UPLOAD_API_TOKEN")
            .ok()
            .map(|v| v.trim().to_string())
            .unwrap_or_default();

        let internal_api_secret = env::var("VPS_API_SECRET")
            .ok()
            .map(|v| v.trim().to_string())
            .unwrap_or_default();

        let turnstile_site_key = env::var("TURNSTILE_SITE_KEY")
            .ok()
            .or_else(|| env::var("NEXT_PUBLIC_TURNSTILE_SITE_KEY").ok())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_TEST_TURNSTILE_SITE_KEY.to_string());

        let turnstile_secret_key = env::var("TURNSTILE_SECRET_KEY")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_TEST_TURNSTILE_SECRET_KEY.to_string());

        let admin_email = env::var("ADMIN_EMAIL")
            .ok()
            .map(|v| v.trim().to_lowercase())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_ADMIN_EMAIL.to_string());

        let admin_password_salt = env::var("ADMIN_PASSWORD_SALT")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_ADMIN_PASSWORD_SALT.to_string());

        let admin_password_iterations = env::var("ADMIN_PASSWORD_ITERATIONS")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .filter(|&n| n >= 10_000)
            .unwrap_or(DEFAULT_ADMIN_PASSWORD_ITERATIONS);

        let admin_password_hash = env::var("ADMIN_PASSWORD_HASH")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_ADMIN_PASSWORD_HASH.to_string());

        let admin_token_secret = env::var("ADMIN_TOKEN_SECRET")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_ADMIN_TOKEN_SECRET.to_string());

        let is_prod = env::var("RUST_ENV")
            .or_else(|_| env::var("NODE_ENV"))
            .map(|v| v.eq_ignore_ascii_case("production"))
            .unwrap_or(false);

        let secure_cookie = env::var("SECURE_COOKIE")
            .ok()
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(is_prod);

        Ok(Self {
            host,
            port,
            database_url,
            db_pool_size,
            upload_dir,
            fallback_upload_dir,
            public_dir: cwd.join("public"),
            static_dir: cwd.join("static"),
            public_upload_base_url,
            upload_api_token,
            internal_api_secret,
            api_cache_ttl_ms,
            turnstile_site_key,
            turnstile_secret_key,
            admin_email,
            admin_password_salt,
            admin_password_iterations,
            admin_password_hash,
            admin_token_secret,
            secure_cookie,
        })
    }
}
