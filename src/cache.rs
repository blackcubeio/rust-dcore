//! The cache of the results: what the application gives, and one in the memory of the process.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use moka::Expiry;

/// What a cache of the application raises.
pub type CacheError = Box<dyn std::error::Error + Send + Sync>;

/// Where the results are kept: Redis, the memory of the process…
#[async_trait]
pub trait Cache: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, CacheError>;

    /// Keeps a value, for as long as the cache lives without a `ttl`.
    async fn set(&self, key: &str, value: Vec<u8>, ttl: Option<Duration>) -> Result<(), CacheError>;

    async fn delete(&self, key: &str) -> Result<(), CacheError>;
}

#[derive(Clone)]
struct MemoryEntry {
    value: Vec<u8>,
    ttl: Option<Duration>,
}

struct MemoryExpiry;

impl Expiry<String, MemoryEntry> for MemoryExpiry {
    fn expire_after_create(&self, _key: &String, entry: &MemoryEntry, _created_at: Instant) -> Option<Duration> {
        entry.ttl
    }

    fn expire_after_update(
        &self,
        _key: &String,
        entry: &MemoryEntry,
        _updated_at: Instant,
        _left: Option<Duration>,
    ) -> Option<Duration> {
        entry.ttl
    }
}

/// A cache in the memory of the process (`moka`): each instance of the application has its own.
pub struct MemoryCache {
    entries: moka::future::Cache<String, MemoryEntry>,
}

impl MemoryCache {
    /// * `capacity` — how many results are kept, the least used ones leave first
    pub fn new(capacity: u64) -> Self {
        Self {
            entries: moka::future::Cache::builder()
                .max_capacity(capacity)
                .expire_after(MemoryExpiry)
                .build(),
        }
    }
}

#[async_trait]
impl Cache for MemoryCache {
    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, CacheError> {
        Ok(self.entries.get(key).await.map(|entry| entry.value))
    }

    async fn set(&self, key: &str, value: Vec<u8>, ttl: Option<Duration>) -> Result<(), CacheError> {
        self.entries.insert(key.to_owned(), MemoryEntry { value, ttl }).await;

        Ok(())
    }

    async fn delete(&self, key: &str) -> Result<(), CacheError> {
        self.entries.invalidate(key).await;

        Ok(())
    }
}
