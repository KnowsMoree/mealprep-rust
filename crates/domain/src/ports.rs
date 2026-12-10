//! Ports: the traits the service depends on, implemented by SQLx, Redis and
//! in-memory fakes. The service is generic over them, so tests need no
//! infrastructure.

use uuid::Uuid;

use crate::{
    Ingredient, IngredientPrice, IngredientSnapshot, MealPrep, MealPrepDay, MealPrepFilter,
    Recipe, RecipeIngredient, Idr,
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
    async fn insert(&self, prep: &MealPrep) -> Result<(), RepositoryError>;
    async fn find(&self, id: Uuid) -> Result<Option<MealPrep>, RepositoryError>;
    async fn insert_snapshot(
        &self,
        prep_id: Uuid,
        items: &[IngredientSnapshot],
    ) -> Result<(), RepositoryError>;
    async fn insert_days(&self, prep_id: Uuid, days: &[MealPrepDay]) -> Result<(), RepositoryError>;
    async fn find_days(&self, prep_id: Uuid) -> Result<Vec<MealPrepDay>, RepositoryError>;
    async fn find_snapshot(
        &self,
        prep_id: Uuid,
    ) -> Result<Vec<IngredientSnapshot>, RepositoryError>;
    async fn update_day(&self, day: &MealPrepDay) -> Result<(), RepositoryError>;
    async fn update(&self, prep: &MealPrep) -> Result<(), RepositoryError>;
    async fn list(&self, filter: &MealPrepFilter) -> Result<Vec<MealPrep>, RepositoryError>;
    async fn submitted_totals(&self, owner: &str, limit: i64) -> Result<Vec<Idr>, RepositoryError>;
}

pub trait IngredientRepository {
    async fn available_snapshot(
        &self,
        region: &str,
    ) -> Result<Vec<IngredientSnapshot>, RepositoryError>;
    async fn insert_ingredient(&self, ingredient: &Ingredient) -> Result<(), RepositoryError>;
    async fn insert_price(&self, price: &IngredientPrice) -> Result<(), RepositoryError>;
    async fn list_ingredients(&self) -> Result<Vec<Ingredient>, RepositoryError>;
}

pub trait RecipeRepository {
    async fn list_recipes(&self) -> Result<Vec<Recipe>, RepositoryError>;
    async fn ingredients_for(
        &self,
        recipe_id: Uuid,
    ) -> Result<Vec<RecipeIngredient>, RepositoryError>;
}

pub trait Cache {
    async fn get(&self, key: &str) -> Result<Option<String>, CacheError>;
    async fn set(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), CacheError>;
    async fn delete(&self, key: &str) -> Result<(), CacheError>;
}

/// A short-lived lease (`SET NX EX`) that coalesces duplicate in-flight work.
pub trait IdempotencyStore {
    async fn acquire(&self, key: &str, ttl_secs: u64) -> Result<bool, CacheError>;
    async fn release(&self, key: &str) -> Result<(), CacheError>;
}
