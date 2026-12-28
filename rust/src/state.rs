use std::sync::Arc;
use std::time::Instant;

use crate::cache::TtlCache;
use crate::config::AppConfig;
use crate::db::MemoryRepository;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub repo: Option<MemoryRepository>,
    pub cache: Arc<TtlCache>,
    pub http_client: reqwest::Client,
    pub started_at: Instant,
}

impl AppState {
    pub fn new(config: AppConfig, repo: Option<MemoryRepository>) -> Self {
        let cache = Arc::new(TtlCache::new(config.api_cache_ttl_ms));
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .expect("failed to build reqwest client");

        Self {
            config: Arc::new(config),
            repo,
            cache,
            http_client,
            started_at: Instant::now(),
        }
    }

    pub fn require_repo(&self) -> Result<&MemoryRepository, String> {
        self.repo
            .as_ref()
            .ok_or_else(|| "Database connection is not initialized".to_string())
    }
}
