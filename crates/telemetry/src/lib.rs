//! Tracing setup: pretty logs locally, JSON in production, filter from config.

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;

/// A log filter string that `tracing-subscriber` rejected.
#[derive(Debug, thiserror::Error)]
pub enum FilterError {
    #[error("invalid log filter: {0}")]
    Invalid(String),
}

/// Parse a `tracing` env-filter directive such as `info,mealprep=debug`.
pub fn parse_filter(filter: &str) -> Result<EnvFilter, FilterError> {
    EnvFilter::try_new(filter).map_err(|e| FilterError::Invalid(e.to_string()))
}

/// Install the global subscriber. Invalid filters fall back to `info`, and a
/// second call (common in tests) is a no-op instead of a panic.
pub fn init_tracing(filter: &str, json: bool) {
    let env_filter = parse_filter(filter).unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = fmt::Subscriber::builder().with_env_filter(env_filter);
    if json {
        let _ = builder.json().try_init();
    } else {
        let _ = builder.try_init();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_parsing_accepts_valid_and_rejects_invalid() {
        assert!(parse_filter("info,mealprep=debug").is_ok());
        assert!(parse_filter("bogus==").is_err());
    }
}
