//! Cache adapters. Redis is the production one; in-memory fakes live with the
//! repository fakes for tests.

pub mod redis;

pub use redis::RedisCache;
