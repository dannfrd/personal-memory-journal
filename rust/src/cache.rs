use std::collections::HashMap;
use std::sync::RwLock;
use std::time::{Duration, Instant};

const MAX_CACHE_ENTRIES: usize = 200;

struct CacheEntry {
    value: String,
    expires_at: Instant,
}

pub struct TtlCache {
    default_ttl: Duration,
    entries: RwLock<HashMap<String, CacheEntry>>,
}

impl TtlCache {
    pub fn new(ttl_ms: u64) -> Self {
        Self {
            default_ttl: Duration::from_millis(ttl_ms.max(1_000)),
            entries: RwLock::new(HashMap::with_capacity(64)),
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        let now = Instant::now();
        {
            let guard = self.entries.read().ok()?;
            if let Some(entry) = guard.get(key) {
                if now <= entry.expires_at {
                    return Some(entry.value.clone());
                }
            } else {
                return None;
            }
        }
        if let Ok(mut guard) = self.entries.write() {
            if let Some(entry) = guard.get(key) {
                if now > entry.expires_at {
                    guard.remove(key);
                }
            }
        }
        None
    }

    pub fn set(&self, key: String, value: String) {
        if let Ok(mut guard) = self.entries.write() {
            let now = Instant::now();
            if guard.len() >= MAX_CACHE_ENTRIES {
                guard.retain(|_, v| now <= v.expires_at);
                if guard.len() >= MAX_CACHE_ENTRIES {
                    if let Some(oldest_key) = guard
                        .iter()
                        .min_by_key(|(_, v)| v.expires_at)
                        .map(|(k, _)| k.clone())
                    {
                        guard.remove(&oldest_key);
                    }
                }
            }
            guard.insert(
                key,
                CacheEntry {
                    value,
                    expires_at: now + self.default_ttl,
                },
            );
        }
    }

    pub fn invalidate(&self, prefix: &str) {
        if let Ok(mut guard) = self.entries.write() {
            if prefix.is_empty() {
                guard.clear();
            } else {
                guard.retain(|k, _| !k.starts_with(prefix) && !k.starts_with("memories:list"));
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.read().map(|g| g.len()).unwrap_or(0)
    }
}
