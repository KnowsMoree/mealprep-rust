//! HTTP layer: shared state, DTOs, handlers and the full router.

use std::sync::Arc;

use axum::Router;
use mealprep_domain::{
    Cache, IdempotencyStore, IngredientRepository, MealPrepRepository, RecipeRepository,
};
use sqlx::PgPool;

use crate::service::MealPrepService;

pub mod dto;
pub mod health;
pub mod ingredients;
pub mod mealpreps;

/// The repository capabilities the service needs, as one bound.
pub trait AppRepositories: MealPrepRepository + IngredientRepository + RecipeRepository {}
impl<T: MealPrepRepository + IngredientRepository + RecipeRepository> AppRepositories for T {}

/// The cache capabilities the service needs, as one bound.
pub trait AppCache: Cache + IdempotencyStore {}
impl<T: Cache + IdempotencyStore> AppCache for T {}

pub struct AppState<R, C> {
    pub service: Arc<MealPrepService<R, C>>,
    pub pool: PgPool,
}

impl<R, C> AppState<R, C> {
    pub fn new(service: Arc<MealPrepService<R, C>>, pool: PgPool) -> Self {
        Self { service, pool }
    }
}

impl<R, C> Clone for AppState<R, C> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            pool: self.pool.clone(),
        }
    }
}

/// The whole HTTP surface: health plus every spec-table route.
pub fn router<R, C>(state: AppState<R, C>) -> Router
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    let pool = state.pool.clone();
    Router::new()
        .merge(mealpreps::router(state.clone()))
        .merge(ingredients::router(state))
        .merge(health::health_router(pool))
}
