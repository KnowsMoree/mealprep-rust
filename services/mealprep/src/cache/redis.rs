//! Redis cache + idempotency lease. Every runtime Redis error degrades instead
//! of failing the request: reads miss, writes are dropped, leases fail open.

use mealprep_domain::{Cache, CacheError, IdempotencyStore};
use redis::aio::ConnectionManager;

pub struct RedisCache {
    manager: ConnectionManager,
}

impl RedisCache {
    pub async fn new(url: &str) -> Result<Self, CacheError> {
        let client = redis::Client::open(url).map_err(|e| {
            tracing::warn!(error = %e, "invalid redis url");
            CacheError::Unavailable
        })?;
        let manager = ConnectionManager::new(client).await.map_err(|e| {
            tracing::warn!(error = %e, "could not connect to redis");
            CacheError::Unavailable
        })?;
        Ok(Self { manager })
    }
}

impl Cache for RedisCache {
    async fn get(&self, key: &str) -> Result<Option<String>, CacheError> {
        let mut conn = self.manager.clone();
        match redis::cmd("GET")
            .arg(key)
            .query_async::<Option<String>>(&mut conn)
            .await
        {
            Ok(value) => Ok(value),
            Err(e) => {
                tracing::warn!(error = %e, key, "redis GET failed; falling back to database");
                Ok(None)
            }
        }
    }

    async fn set(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), CacheError> {
        let mut conn = self.manager.clone();
        if let Err(e) = redis::cmd("SET")
            .arg(key)
            .arg(value)
            .arg("EX")
            .arg(ttl_secs)
            .query_async::<()>(&mut conn)
            .await
        {
            tracing::warn!(error = %e, key, "redis SET failed; continuing without cache");
        }
        Ok(())
    }

    async fn delete(&self, key: &str) -> Result<(), CacheError> {
        let mut conn = self.manager.clone();
        if let Err(e) = redis::cmd("DEL")
            .arg(key)
            .query_async::<()>(&mut conn)
            .await
        {
            tracing::warn!(error = %e, key, "redis DEL failed; continuing");
        }
        Ok(())
    }
}

impl IdempotencyStore for RedisCache {
    async fn acquire(&self, key: &str, ttl_secs: u64) -> Result<bool, CacheError> {
        let mut conn = self.manager.clone();
        match redis::cmd("SET")
            .arg(key)
            .arg("1")
            .arg("NX")
            .arg("EX")
            .arg(ttl_secs)
            .query_async::<Option<String>>(&mut conn)
            .await
        {
            Ok(value) => Ok(value.is_some()),
            Err(e) => {
                tracing::warn!(error = %e, key, "redis lease failed; failing open");
                Ok(true)
            }
        }
    }

    async fn release(&self, key: &str) -> Result<(), CacheError> {
        self.delete(key).await
    }
}
