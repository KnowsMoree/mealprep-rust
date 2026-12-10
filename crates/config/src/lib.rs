//! Environment-backed application configuration, validated once at startup.

use std::collections::HashMap;

/// Fully resolved configuration for a service process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub database_url: String,
    pub redis_url: String,
    pub http_host: String,
    pub http_port: u16,
    pub log_filter: String,
    pub log_json: bool,
    pub database_max_connections: u32,
    pub generation_max_concurrency: usize,
    pub cache_ttl_secs: u64,
    pub request_timeout_ms: u64,
    pub shutdown_timeout_secs: u64,
}

/// A configuration key was missing or could not be parsed.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing required environment variable {0}")]
    Missing(&'static str),
    #[error("invalid value for {key}: {value:?}")]
    Invalid { key: &'static str, value: String },
}

impl AppConfig {
    /// Parse configuration from any iterator of key/value pairs.
    ///
    /// Pure: it never reads the process environment, which keeps it testable.
    pub fn parse<I, K, V>(entries: I) -> Result<Self, ConfigError>
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let map: HashMap<String, String> = entries
            .into_iter()
            .map(|(k, v)| (k.as_ref().to_owned(), v.as_ref().to_owned()))
            .collect();

        let required = |key: &'static str| -> Result<String, ConfigError> {
            map.get(key).cloned().ok_or(ConfigError::Missing(key))
        };
        let number = |key: &'static str, default: &str| -> Result<u64, ConfigError> {
            let raw = map.get(key).map(String::as_str).unwrap_or(default);
            raw.parse().map_err(|_| ConfigError::Invalid {
                key,
                value: raw.to_owned(),
            })
        };

        Ok(Self {
            database_url: required("DATABASE_URL")?,
            redis_url: required("REDIS_URL")?,
            http_host: map
                .get("HTTP_HOST")
                .cloned()
                .unwrap_or_else(|| "0.0.0.0".to_owned()),
            http_port: u16::try_from(number("HTTP_PORT", "3000")?).map_err(|_| {
                ConfigError::Invalid {
                    key: "HTTP_PORT",
                    value: map.get("HTTP_PORT").cloned().unwrap_or_default(),
                }
            })?,
            log_filter: map
                .get("LOG_FILTER")
                .cloned()
                .unwrap_or_else(|| "info".to_owned()),
            log_json: map
                .get("LOG_JSON")
                .is_some_and(|v| matches!(v.as_str(), "1" | "true" | "yes")),
            database_max_connections: u32::try_from(number("DATABASE_MAX_CONNECTIONS", "10")?)
                .map_err(|_| ConfigError::Invalid {
                    key: "DATABASE_MAX_CONNECTIONS",
                    value: map
                        .get("DATABASE_MAX_CONNECTIONS")
                        .cloned()
                        .unwrap_or_default(),
                })?,
            generation_max_concurrency: usize::try_from(number("GENERATION_MAX_CONCURRENCY", "4")?)
                .map_err(|_| ConfigError::Invalid {
                    key: "GENERATION_MAX_CONCURRENCY",
                    value: map
                        .get("GENERATION_MAX_CONCURRENCY")
                        .cloned()
                        .unwrap_or_default(),
                })?,
            cache_ttl_secs: number("CACHE_TTL_SECS", "300")?,
            request_timeout_ms: number("REQUEST_TIMEOUT_MS", "5000")?,
            shutdown_timeout_secs: number("SHUTDOWN_TIMEOUT_SECS", "10")?,
        })
    }

    /// Parse configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::parse(std::env::vars())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_uses_defaults_and_requires_urls() {
        let cfg = AppConfig::parse([
            ("DATABASE_URL", "postgres://u:p@localhost/db"),
            ("REDIS_URL", "redis://localhost:6379"),
        ])
        .unwrap();
        assert_eq!(cfg.http_port, 3000);
        assert_eq!(cfg.database_max_connections, 10);
        assert_eq!(cfg.generation_max_concurrency, 4);
        assert_eq!(cfg.cache_ttl_secs, 300);
        assert_eq!(cfg.request_timeout_ms, 5000);
        assert_eq!(cfg.shutdown_timeout_secs, 10);
        assert!(AppConfig::parse([("REDIS_URL", "redis://localhost:6379")]).is_err());
        assert!(
            AppConfig::parse([
                ("DATABASE_URL", "postgres://u:p@localhost/db"),
                ("REDIS_URL", "redis://localhost:6379"),
                ("HTTP_PORT", "not-a-number"),
            ])
            .is_err()
        );
    }
}
