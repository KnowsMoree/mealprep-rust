//! Cache adapters. Redis is the production one; in-memory fakes live with the
//! repository fakes for tests.

pub mod redis;

pub use redis::RedisCache;

use mealprep_domain::{Cache, CacheError, IdempotencyStore};

/// A cache that always misses and never blocks work, used when Redis is
/// unavailable at startup: correctness lives in PostgreSQL.
#[derive(Default)]
pub struct NoopCache;

impl Cache for NoopCache {
    async fn get(&self, _key: &str) -> Result<Option<String>, CacheError> {
        Ok(None)
    }

    async fn set(&self, _key: &str, _value: &str, _ttl_secs: u64) -> Result<(), CacheError> {
        Ok(())
    }

    async fn delete(&self, _key: &str) -> Result<(), CacheError> {
        Ok(())
    }
}

impl IdempotencyStore for NoopCache {
    async fn acquire(&self, _key: &str, _ttl_secs: u64) -> Result<bool, CacheError> {
        Ok(true)
    }

    async fn release(&self, _key: &str) -> Result<(), CacheError> {
        Ok(())
    }
}

/// The cache the service actually runs with: Redis when it is reachable,
/// otherwise a no-op that degrades to the database.
pub enum CacheBackend {
    Redis(RedisCache),
    Noop(NoopCache),
}

impl CacheBackend {
    pub async fn from_url(url: &str) -> Self {
        match RedisCache::new(url).await {
            Ok(redis) => Self::Redis(redis),
            Err(e) => {
                tracing::warn!(error = %e, "redis unavailable at startup; running without cache");
                Self::Noop(NoopCache)
            }
        }
    }
}

impl Cache for CacheBackend {
    async fn get(&self, key: &str) -> Result<Option<String>, CacheError> {
        match self {
            Self::Redis(cache) => cache.get(key).await,
            Self::Noop(cache) => cache.get(key).await,
        }
    }

    async fn set(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), CacheError> {
        match self {
            Self::Redis(cache) => cache.set(key, value, ttl_secs).await,
            Self::Noop(cache) => cache.set(key, value, ttl_secs).await,
        }
    }

    async fn delete(&self, key: &str) -> Result<(), CacheError> {
        match self {
            Self::Redis(cache) => cache.delete(key).await,
            Self::Noop(cache) => cache.delete(key).await,
        }
    }
}

impl IdempotencyStore for CacheBackend {
    async fn acquire(&self, key: &str, ttl_secs: u64) -> Result<bool, CacheError> {
        match self {
            Self::Redis(cache) => cache.acquire(key, ttl_secs).await,
            Self::Noop(cache) => cache.acquire(key, ttl_secs).await,
        }
    }

    async fn release(&self, key: &str) -> Result<(), CacheError> {
        match self {
            Self::Redis(cache) => cache.release(key).await,
            Self::Noop(cache) => cache.release(key).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unavailable_redis_falls_back_to_a_noop_cache() {
        let backend = CacheBackend::from_url("not-a-redis-url").await;
        assert!(matches!(backend, CacheBackend::Noop(_)));
        assert!(backend.get("cache:1").await.unwrap().is_none());
        backend.set("cache:1", "{}", 10).await.unwrap();
        backend.delete("cache:1").await.unwrap();
        assert!(backend.acquire("generation:1", 10).await.unwrap());
        backend.release("generation:1").await.unwrap();
    }
}
