//! In-memory implementations of the domain ports, used by unit tests so the
//! service suite runs with no database or Redis.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chrono::NaiveDateTime;
use mealprep_domain::{
    Cache, CacheError, IdempotencyStore, Idr, Ingredient, IngredientPrice, IngredientRepository,
    IngredientSnapshot, MealPrep, MealPrepDay, MealPrepFilter, MealPrepRepository, MealPrepStatus,
    Recipe, RecipeIngredient, RecipeRepository, RepositoryError,
};
use uuid::Uuid;

/// A fake store shared by the service tests. Fields are public so a test can
/// seed data and assert counters.
#[derive(Default)]
pub struct InMemoryRepositories {
    pub preps: Arc<Mutex<HashMap<Uuid, MealPrep>>>,
    pub snapshots: Arc<Mutex<HashMap<Uuid, Vec<IngredientSnapshot>>>>,
    pub days: Arc<Mutex<HashMap<Uuid, Vec<MealPrepDay>>>>,
    pub ingredients: Arc<Mutex<HashMap<Uuid, Ingredient>>>,
    pub prices: Arc<Mutex<Vec<IngredientPrice>>>,
    pub recipes: Arc<Mutex<Vec<Recipe>>>,
    pub recipe_ingredients: Arc<Mutex<HashMap<Uuid, Vec<RecipeIngredient>>>>,
    pub insert_days_calls: Arc<AtomicUsize>,
    pub find_days_calls: Arc<AtomicUsize>,
}

impl InMemoryRepositories {
    pub fn insert_days_count(&self) -> usize {
        self.insert_days_calls.load(Ordering::SeqCst)
    }

    pub fn find_days_count(&self) -> usize {
        self.find_days_calls.load(Ordering::SeqCst)
    }
}

impl MealPrepRepository for InMemoryRepositories {
    async fn insert(&self, prep: &MealPrep) -> Result<(), RepositoryError> {
        self.preps.lock().unwrap().insert(prep.id, prep.clone());
        Ok(())
    }

    async fn find(&self, id: Uuid) -> Result<Option<MealPrep>, RepositoryError> {
        Ok(self.preps.lock().unwrap().get(&id).cloned())
    }

    async fn insert_snapshot(
        &self,
        prep_id: Uuid,
        items: &[IngredientSnapshot],
    ) -> Result<(), RepositoryError> {
        self.snapshots
            .lock()
            .unwrap()
            .insert(prep_id, items.to_vec());
        Ok(())
    }

    async fn insert_days(
        &self,
        prep_id: Uuid,
        days: &[MealPrepDay],
    ) -> Result<(), RepositoryError> {
        self.insert_days_calls.fetch_add(1, Ordering::SeqCst);
        let mut stored = self.days.lock().unwrap();
        let entry = stored.entry(prep_id).or_default();
        for day in days {
            // Mirror the DB's UNIQUE (meal_prep_id, day_date) constraint.
            if !entry.iter().any(|d| d.day_date == day.day_date) {
                entry.push(day.clone());
            }
        }
        Ok(())
    }

    async fn find_days(&self, prep_id: Uuid) -> Result<Vec<MealPrepDay>, RepositoryError> {
        self.find_days_calls.fetch_add(1, Ordering::SeqCst);
        let mut days = self
            .days
            .lock()
            .unwrap()
            .get(&prep_id)
            .cloned()
            .unwrap_or_default();
        days.sort_by_key(|d| d.day_date);
        Ok(days)
    }

    async fn find_snapshot(
        &self,
        prep_id: Uuid,
    ) -> Result<Vec<IngredientSnapshot>, RepositoryError> {
        Ok(self
            .snapshots
            .lock()
            .unwrap()
            .get(&prep_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn update_day(&self, day: &MealPrepDay) -> Result<(), RepositoryError> {
        let mut stored = self.days.lock().unwrap();
        if let Some(days) = stored.get_mut(&day.meal_prep_id)
            && let Some(slot) = days.iter_mut().find(|d| d.id == day.id)
        {
            *slot = day.clone();
        }
        Ok(())
    }

    async fn update_estimate(&self, id: Uuid, total: Idr) -> Result<(), RepositoryError> {
        if let Some(prep) = self.preps.lock().unwrap().get_mut(&id) {
            prep.estimated_total = total;
        }
        Ok(())
    }

    async fn update_budget(
        &self,
        id: Uuid,
        budget: Idr,
        total: Idr,
    ) -> Result<(), RepositoryError> {
        if let Some(prep) = self.preps.lock().unwrap().get_mut(&id) {
            prep.budget = Some(budget);
            prep.estimated_total = total;
        }
        Ok(())
    }

    async fn mark_menu_generated(&self, id: Uuid, total: Idr) -> Result<(), RepositoryError> {
        if let Some(prep) = self.preps.lock().unwrap().get_mut(&id)
            && prep.status != MealPrepStatus::Submitted
        {
            prep.status = MealPrepStatus::MenuGenerated;
            prep.estimated_total = total;
        }
        Ok(())
    }

    async fn mark_submitted(
        &self,
        id: Uuid,
        total: Idr,
        submitted_at: NaiveDateTime,
    ) -> Result<bool, RepositoryError> {
        let mut preps = self.preps.lock().unwrap();
        match preps.get_mut(&id) {
            Some(prep) if prep.status != MealPrepStatus::Submitted => {
                prep.status = MealPrepStatus::Submitted;
                prep.submitted_at = Some(submitted_at);
                prep.estimated_total = total;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    async fn list(&self, filter: &MealPrepFilter) -> Result<Vec<MealPrep>, RepositoryError> {
        let preps = self.preps.lock().unwrap();
        let mut rows: Vec<MealPrep> = preps
            .values()
            .filter(|p| filter.owner.as_ref().is_none_or(|o| &p.owner == o))
            .filter(|p| filter.from.is_none_or(|f| p.week_start >= f))
            .filter(|p| filter.to.is_none_or(|t| p.week_start <= t))
            .filter(|p| filter.status.is_none_or(|s| p.status == s))
            .cloned()
            .collect();
        rows.sort_by_key(|p| std::cmp::Reverse(p.week_start));
        Ok(rows
            .into_iter()
            .skip(filter.offset as usize)
            .take(filter.limit as usize)
            .collect())
    }

    async fn submitted_totals(&self, owner: &str, limit: i64) -> Result<Vec<Idr>, RepositoryError> {
        let preps = self.preps.lock().unwrap();
        let mut rows: Vec<MealPrep> = preps
            .values()
            .filter(|p| p.owner == owner && p.status == MealPrepStatus::Submitted)
            .cloned()
            .collect();
        rows.sort_by_key(|p| std::cmp::Reverse(p.submitted_at));
        Ok(rows
            .into_iter()
            .take(limit as usize)
            .map(|p| p.estimated_total)
            .collect())
    }
}

impl IngredientRepository for InMemoryRepositories {
    async fn available_snapshot(
        &self,
        region: &str,
    ) -> Result<Vec<IngredientSnapshot>, RepositoryError> {
        let ingredients = self.ingredients.lock().unwrap();
        let prices = self.prices.lock().unwrap();
        Ok(ingredients
            .values()
            .filter(|i| i.available && i.region == region)
            .filter_map(|i| {
                let price = prices
                    .iter()
                    .filter(|p| p.ingredient_id == i.id)
                    .max_by_key(|p| (p.effective_from, p.id))?;
                Some(IngredientSnapshot {
                    ingredient_id: i.id,
                    name: i.name.clone(),
                    unit: i.unit,
                    price: price.price,
                })
            })
            .collect())
    }

    async fn insert_ingredient(&self, ingredient: &Ingredient) -> Result<(), RepositoryError> {
        self.ingredients
            .lock()
            .unwrap()
            .insert(ingredient.id, ingredient.clone());
        Ok(())
    }

    async fn insert_price(&self, price: &IngredientPrice) -> Result<(), RepositoryError> {
        self.prices.lock().unwrap().push(price.clone());
        Ok(())
    }

    async fn list_ingredients(&self) -> Result<Vec<Ingredient>, RepositoryError> {
        Ok(self.ingredients.lock().unwrap().values().cloned().collect())
    }
}

impl RecipeRepository for InMemoryRepositories {
    async fn list_recipes(&self) -> Result<Vec<Recipe>, RepositoryError> {
        Ok(self.recipes.lock().unwrap().clone())
    }

    async fn ingredients_for(
        &self,
        recipe_id: Uuid,
    ) -> Result<Vec<RecipeIngredient>, RepositoryError> {
        // Mirrors SQLx: an unknown recipe simply has no requirements.
        Ok(self
            .recipe_ingredients
            .lock()
            .unwrap()
            .get(&recipe_id)
            .cloned()
            .unwrap_or_default())
    }
}

/// A fake cache + idempotency store. [`Default`] gives a working store.
#[derive(Default)]
pub struct InMemoryCache {
    pub data: Arc<Mutex<HashMap<String, String>>>,
    pub leases: Arc<Mutex<HashSet<String>>>,
}

impl Cache for InMemoryCache {
    async fn get(&self, key: &str) -> Result<Option<String>, CacheError> {
        Ok(self.data.lock().unwrap().get(key).cloned())
    }

    async fn set(&self, key: &str, value: &str, _ttl_secs: u64) -> Result<(), CacheError> {
        self.data
            .lock()
            .unwrap()
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    async fn delete(&self, key: &str) -> Result<(), CacheError> {
        self.data.lock().unwrap().remove(key);
        Ok(())
    }
}

impl IdempotencyStore for InMemoryCache {
    async fn acquire(&self, key: &str, _ttl_secs: u64) -> Result<bool, CacheError> {
        Ok(self.leases.lock().unwrap().insert(key.to_owned()))
    }

    async fn release(&self, key: &str) -> Result<(), CacheError> {
        self.leases.lock().unwrap().remove(key);
        Ok(())
    }
}

/// A cache that is always down, for testing graceful degradation.
#[derive(Default)]
pub struct FailingCache;

impl Cache for FailingCache {
    async fn get(&self, _key: &str) -> Result<Option<String>, CacheError> {
        Err(CacheError::Unavailable)
    }

    async fn set(&self, _key: &str, _value: &str, _ttl_secs: u64) -> Result<(), CacheError> {
        Err(CacheError::Unavailable)
    }

    async fn delete(&self, _key: &str) -> Result<(), CacheError> {
        Err(CacheError::Unavailable)
    }
}

impl IdempotencyStore for FailingCache {
    async fn acquire(&self, _key: &str, _ttl_secs: u64) -> Result<bool, CacheError> {
        Err(CacheError::Unavailable)
    }

    async fn release(&self, _key: &str) -> Result<(), CacheError> {
        Err(CacheError::Unavailable)
    }
}

/// A working cache with call counters, for asserting cache behaviour.
#[derive(Default)]
pub struct CountingCache {
    pub inner: InMemoryCache,
    pub gets: Arc<AtomicUsize>,
    pub sets: Arc<AtomicUsize>,
    pub deletes: Arc<AtomicUsize>,
}

impl CountingCache {
    pub fn get_count(&self) -> usize {
        self.gets.load(Ordering::SeqCst)
    }

    pub fn set_count(&self) -> usize {
        self.sets.load(Ordering::SeqCst)
    }

    pub fn delete_count(&self) -> usize {
        self.deletes.load(Ordering::SeqCst)
    }
}

impl Cache for CountingCache {
    async fn get(&self, key: &str) -> Result<Option<String>, CacheError> {
        self.gets.fetch_add(1, Ordering::SeqCst);
        self.inner.get(key).await
    }

    async fn set(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), CacheError> {
        self.sets.fetch_add(1, Ordering::SeqCst);
        self.inner.set(key, value, ttl_secs).await
    }

    async fn delete(&self, key: &str) -> Result<(), CacheError> {
        self.deletes.fetch_add(1, Ordering::SeqCst);
        self.inner.delete(key).await
    }
}

impl IdempotencyStore for CountingCache {
    async fn acquire(&self, key: &str, ttl_secs: u64) -> Result<bool, CacheError> {
        self.inner.acquire(key, ttl_secs).await
    }

    async fn release(&self, key: &str) -> Result<(), CacheError> {
        self.inner.release(key).await
    }
}
