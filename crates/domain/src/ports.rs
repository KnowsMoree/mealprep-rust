//! Ports: the traits the service depends on, implemented by SQLx, Redis and
//! in-memory fakes. The service is generic over them, so tests need no
//! infrastructure.
//!
//! Methods return `impl Future + Send` instead of `async fn` so the HTTP
//! handlers built on top of the service stay `Send` (Axum requires it). The
//! implementations still use `async` blocks.

use std::future::Future;

use uuid::Uuid;

use crate::{
    Idr, Ingredient, IngredientPrice, IngredientSnapshot, MealPrep, MealPrepDay, MealPrepFilter,
    Recipe, RecipeIngredient,
};

/// A storage failure. The repository layer maps driver errors into this.
#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    #[error("repository unavailable: {0}")]
    Unavailable(String),
    #[error("unexpected repository failure: {0}")]
    Unexpected(String),
}

/// A cache failure. Callers may degrade to the database instead of failing.
#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("cache unavailable")]
    Unavailable,
}

pub trait MealPrepRepository {
    fn insert(&self, prep: &MealPrep) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn find(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<MealPrep>, RepositoryError>> + Send;
    fn insert_snapshot(
        &self,
        prep_id: Uuid,
        items: &[IngredientSnapshot],
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn insert_days(
        &self,
        prep_id: Uuid,
        days: &[MealPrepDay],
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn find_days(
        &self,
        prep_id: Uuid,
    ) -> impl Future<Output = Result<Vec<MealPrepDay>, RepositoryError>> + Send;
    fn find_snapshot(
        &self,
        prep_id: Uuid,
    ) -> impl Future<Output = Result<Vec<IngredientSnapshot>, RepositoryError>> + Send;
    fn update_day(
        &self,
        day: &MealPrepDay,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn update_estimate(
        &self,
        id: Uuid,
        total: Idr,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn update_budget(
        &self,
        id: Uuid,
        budget: Idr,
        total: Idr,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn mark_menu_generated(
        &self,
        id: Uuid,
        total: Idr,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Returns `false` when the prep was already submitted (the caller maps
    /// that to a 409).
    fn mark_submitted(
        &self,
        id: Uuid,
        total: Idr,
        submitted_at: chrono::NaiveDateTime,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;
    fn list(
        &self,
        filter: &MealPrepFilter,
    ) -> impl Future<Output = Result<Vec<MealPrep>, RepositoryError>> + Send;
    fn submitted_totals(
        &self,
        owner: &str,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<Idr>, RepositoryError>> + Send;
}

pub trait IngredientRepository {
    fn available_snapshot(
        &self,
        region: &str,
    ) -> impl Future<Output = Result<Vec<IngredientSnapshot>, RepositoryError>> + Send;
    fn insert_ingredient(
        &self,
        ingredient: &Ingredient,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn insert_price(
        &self,
        price: &IngredientPrice,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn list_ingredients(
        &self,
    ) -> impl Future<Output = Result<Vec<Ingredient>, RepositoryError>> + Send;
}

pub trait RecipeRepository {
    fn list_recipes(&self) -> impl Future<Output = Result<Vec<Recipe>, RepositoryError>> + Send;
    fn ingredients_for(
        &self,
        recipe_id: Uuid,
    ) -> impl Future<Output = Result<Vec<RecipeIngredient>, RepositoryError>> + Send;
}

pub trait Cache {
    fn get(&self, key: &str) -> impl Future<Output = Result<Option<String>, CacheError>> + Send;
    fn set(
        &self,
        key: &str,
        value: &str,
        ttl_secs: u64,
    ) -> impl Future<Output = Result<(), CacheError>> + Send;
    fn delete(&self, key: &str) -> impl Future<Output = Result<(), CacheError>> + Send;
}

/// A short-lived lease (`SET NX EX`) that coalesces duplicate in-flight work.
pub trait IdempotencyStore {
    fn acquire(
        &self,
        key: &str,
        ttl_secs: u64,
    ) -> impl Future<Output = Result<bool, CacheError>> + Send;
    fn release(&self, key: &str) -> impl Future<Output = Result<(), CacheError>> + Send;
}
