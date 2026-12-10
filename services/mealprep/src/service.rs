//! The meal-prep use cases, generic over the repository and cache ports so
//! tests inject in-memory fakes and production injects SQLx + Redis.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{Duration, NaiveDate, Utc};
use common_config::AppConfig;
use common_errors::{AppError, Result};
use mealprep_domain::{
    BudgetSuggestion, Cache, DayStatus, IdempotencyStore, Idr, Ingredient, IngredientPrice,
    IngredientRepository, MealPrep, MealPrepDay, MealPrepDetail, MealPrepFilter,
    MealPrepRepository, MealPrepStatus, Recipe, RecipeIngredient, RecipeRepository,
    RepositoryError,
};
use uuid::Uuid;

use crate::generation::coordinator::GenerationCoordinator;
use crate::generation::{GenerationError, estimate_cost, propose_menu};

/// Everything needed to start a meal prep.
pub struct InitiateInput {
    pub owner: String,
    pub week_start: NaiveDate,
    pub budget: Option<Idr>,
    pub region: String,
}

pub struct MealPrepService<R, C> {
    repo: Arc<R>,
    cache: Arc<C>,
    config: Arc<AppConfig>,
    coordinator: GenerationCoordinator,
}

impl<R, C> MealPrepService<R, C>
where
    R: MealPrepRepository + IngredientRepository + RecipeRepository + Send + Sync + 'static,
    C: Cache + IdempotencyStore + Send + Sync + 'static,
{
    pub fn new(repo: Arc<R>, cache: Arc<C>, config: Arc<AppConfig>) -> Self {
        let coordinator = GenerationCoordinator::new(config.generation_max_concurrency);
        Self {
            repo,
            cache,
            config,
            coordinator,
        }
    }

    /// Start a draft prep and freeze the available ingredients and prices.
    pub async fn initiate(&self, input: InitiateInput) -> Result<MealPrep> {
        let snapshot = self
            .repo
            .available_snapshot(&input.region)
            .await
            .map_err(repo_error)?;
        let prep = MealPrep {
            id: Uuid::new_v4(),
            owner: input.owner,
            week_start: input.week_start,
            budget: input.budget,
            status: MealPrepStatus::Draft,
            estimated_total: Idr::ZERO,
            created_at: Utc::now().naive_utc(),
            submitted_at: None,
        };
        self.repo.insert(&prep).await.map_err(repo_error)?;
        self.repo
            .insert_snapshot(prep.id, &snapshot)
            .await
            .map_err(repo_error)?;
        self.invalidate(prep.id).await;
        Ok(prep)
    }

    /// Propose seven days. Idempotent: an existing full menu is returned as-is,
    /// and concurrent callers for one prep coalesce through the coordinator.
    pub async fn generate(&self, prep_id: Uuid) -> Result<Vec<MealPrepDay>> {
        self.coordinator
            .run_once(prep_id, self.generate_inner(prep_id))
            .await
    }

    async fn generate_inner(&self, prep_id: Uuid) -> Result<Vec<MealPrepDay>> {
        let prep = self.load_prep(prep_id).await?;
        if prep.status == MealPrepStatus::Submitted {
            return Err(AppError::conflict(
                "ALREADY_SUBMITTED",
                "meal prep is already submitted",
            ));
        }
        let existing = self.repo.find_days(prep_id).await.map_err(repo_error)?;
        if existing.len() == 7 {
            // Heal a stale status/estimate left behind by an earlier failed write.
            self.repo
                .mark_menu_generated(prep_id, sum_days(&existing)?)
                .await
                .map_err(repo_error)?;
            return Ok(existing);
        }

        let lease_key = format!("generation:{prep_id}");
        let acquired = self
            .cache
            .acquire(&lease_key, self.config.cache_ttl_secs)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "idempotency lease unavailable; proceeding");
                true
            });
        if !acquired {
            return Err(AppError::conflict(
                "GENERATION_IN_PROGRESS",
                "menu generation is already running for this meal prep",
            ));
        }
        let result = self.generate_menu(prep).await;
        let _ = self.cache.release(&lease_key).await;
        result
    }

    async fn generate_menu(&self, prep: MealPrep) -> Result<Vec<MealPrepDay>> {
        let prep_id = prep.id;
        let snapshot = self.repo.find_snapshot(prep_id).await.map_err(repo_error)?;
        let recipes = self.repo.list_recipes().await.map_err(repo_error)?;
        // Fetch each recipe's requirements concurrently, bounded by the
        // generation semaphore; day assignment itself stays sequential so the
        // "don't repeat a recipe" rule sees the days already assigned.
        let repo = self.repo.clone();
        let requirements: HashMap<Uuid, Vec<RecipeIngredient>> = self
            .coordinator
            .bounded_map(recipes.clone(), move |recipe: Recipe| {
                let repo = repo.clone();
                async move {
                    let required = repo.ingredients_for(recipe.id).await;
                    (recipe.id, required)
                }
            })
            .await
            .into_iter()
            .map(|(id, required)| required.map(|items| (id, items)))
            .collect::<std::result::Result<HashMap<_, _>, _>>()
            .map_err(repo_error)?;

        let dates: Vec<NaiveDate> = (0..7)
            .map(|i| prep.week_start + Duration::days(i))
            .collect();
        let mut menu = propose_menu(&recipes, &requirements, &snapshot, &dates, prep.budget)
            .map_err(|e| match e {
                GenerationError::NoFeasibleRecipe => {
                    AppError::conflict("NO_FEASIBLE_RECIPE", e.to_string())
                }
            })?;
        for day in &mut menu {
            day.meal_prep_id = prep_id;
        }
        self.repo
            .insert_days(prep_id, &menu)
            .await
            .map_err(repo_error)?;

        let days = self.repo.find_days(prep_id).await.map_err(repo_error)?;
        self.repo
            .mark_menu_generated(prep_id, sum_days(&days)?)
            .await
            .map_err(repo_error)?;
        self.invalidate(prep_id).await;
        Ok(days)
    }

    /// Choose a recipe for one day and roll it into the prep estimate.
    pub async fn choose(
        &self,
        prep_id: Uuid,
        date: NaiveDate,
        recipe_id: Uuid,
    ) -> Result<MealPrepDay> {
        let prep = self.load_prep(prep_id).await?;
        if prep.status == MealPrepStatus::Submitted {
            return Err(AppError::conflict(
                "ALREADY_SUBMITTED",
                "meal prep is already submitted",
            ));
        }
        let mut days = self.repo.find_days(prep_id).await.map_err(repo_error)?;
        let day = days
            .iter_mut()
            .find(|d| d.day_date == date)
            .ok_or_else(|| AppError::not_found("DAY_NOT_FOUND", format!("no day {date}")))?;

        let recipes = self.repo.list_recipes().await.map_err(repo_error)?;
        if !recipes.iter().any(|r| r.id == recipe_id) {
            return Err(AppError::not_found(
                "RECIPE_NOT_FOUND",
                format!("no recipe {recipe_id}"),
            ));
        }
        let required = self
            .repo
            .ingredients_for(recipe_id)
            .await
            .map_err(repo_error)?;
        let snapshot = self.repo.find_snapshot(prep_id).await.map_err(repo_error)?;
        let cost = estimate_cost(&required, &snapshot)
            .ok_or_else(|| {
                AppError::bad_request(
                    "RECIPE_UNAVAILABLE",
                    "recipe needs an ingredient that was not available at initiation",
                )
            })?
            .round_to_thousand();

        day.recipe_id = Some(recipe_id);
        day.status = DayStatus::Chosen;
        day.estimated_cost = cost;
        day.over_budget = is_over_budget(prep.budget, cost);
        self.repo.update_day(day).await.map_err(repo_error)?;
        let chosen = day.clone();

        self.repo
            .update_estimate(prep_id, sum_days(&days)?)
            .await
            .map_err(repo_error)?;
        self.invalidate(prep_id).await;
        Ok(chosen)
    }

    /// Require all seven days chosen, then lock the prep.
    pub async fn submit(&self, prep_id: Uuid) -> Result<MealPrep> {
        let mut prep = self.load_prep(prep_id).await?;
        if prep.status == MealPrepStatus::Submitted {
            return Err(AppError::conflict(
                "ALREADY_SUBMITTED",
                "meal prep is already submitted",
            ));
        }
        let days = self.repo.find_days(prep_id).await.map_err(repo_error)?;
        if days.len() != 7 || days.iter().any(|d| d.status != DayStatus::Chosen) {
            return Err(AppError::conflict(
                "INCOMPLETE_MENU",
                "all seven days must be chosen before submit",
            ));
        }
        let submitted_at = Utc::now().naive_utc();
        let total = sum_days(&days)?;
        if !self
            .repo
            .mark_submitted(prep_id, total, submitted_at)
            .await
            .map_err(repo_error)?
        {
            return Err(AppError::conflict(
                "ALREADY_SUBMITTED",
                "meal prep is already submitted",
            ));
        }
        prep.status = MealPrepStatus::Submitted;
        prep.submitted_at = Some(submitted_at);
        prep.estimated_total = total;
        self.invalidate(prep_id).await;
        Ok(prep)
    }

    /// Set the budget before or after submission; status never changes here.
    pub async fn set_budget(&self, prep_id: Uuid, budget: Idr) -> Result<MealPrep> {
        let mut prep = self.load_prep(prep_id).await?;
        prep.budget = Some(budget);
        let mut days = self.repo.find_days(prep_id).await.map_err(repo_error)?;
        for day in &mut days {
            day.over_budget = is_over_budget(Some(budget), day.estimated_cost);
            self.repo.update_day(day).await.map_err(repo_error)?;
        }
        let total = sum_days(&days)?;
        self.repo
            .update_budget(prep_id, budget, total)
            .await
            .map_err(repo_error)?;
        prep.estimated_total = total;
        self.invalidate(prep_id).await;
        Ok(prep)
    }

    /// Detail reads through Redis, falling back to PostgreSQL on any cache
    /// problem so an unavailable cache never turns into a 500.
    pub async fn detail(&self, prep_id: Uuid) -> Result<MealPrepDetail> {
        let key = cache_key(prep_id);
        match self.cache.get(&key).await {
            Ok(Some(raw)) => match serde_json::from_str::<MealPrepDetail>(&raw) {
                Ok(detail) => return Ok(detail),
                Err(e) => tracing::warn!(error = %e, "ignoring unreadable cache entry"),
            },
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "cache unavailable; reading database"),
        }

        let prep = self.load_prep(prep_id).await?;
        let days = self.repo.find_days(prep_id).await.map_err(repo_error)?;
        let snapshot = self.repo.find_snapshot(prep_id).await.map_err(repo_error)?;
        let detail = MealPrepDetail {
            prep,
            days,
            snapshot,
        };
        if let Ok(raw) = serde_json::to_string(&detail)
            && let Err(e) = self.cache.set(&key, &raw, self.config.cache_ttl_secs).await
        {
            tracing::warn!(error = %e, "could not cache meal prep detail");
        }
        Ok(detail)
    }

    pub async fn list(&self, filter: MealPrepFilter) -> Result<Vec<MealPrep>> {
        self.repo.list(&filter).await.map_err(repo_error)
    }

    // Catalog passthroughs the HTTP layer needs; they keep handlers talking to
    // one service instead of reaching into repositories.

    pub async fn ingredients(&self) -> Result<Vec<Ingredient>> {
        self.repo.list_ingredients().await.map_err(repo_error)
    }

    pub async fn add_ingredient(&self, ingredient: Ingredient) -> Result<()> {
        self.repo
            .insert_ingredient(&ingredient)
            .await
            .map_err(repo_error)
    }

    pub async fn add_price(&self, price: IngredientPrice) -> Result<()> {
        let ingredients = self.repo.list_ingredients().await.map_err(repo_error)?;
        if !ingredients.iter().any(|i| i.id == price.ingredient_id) {
            return Err(AppError::not_found(
                "INGREDIENT_NOT_FOUND",
                format!("no ingredient {}", price.ingredient_id),
            ));
        }
        self.repo.insert_price(&price).await.map_err(repo_error)
    }

    pub async fn recipes(&self) -> Result<Vec<Recipe>> {
        self.repo.list_recipes().await.map_err(repo_error)
    }

    /// Average of the owner's last five submitted totals, rounded to 1,000.
    pub async fn suggest_budget(&self, owner: &str) -> Result<BudgetSuggestion> {
        let totals = self
            .repo
            .submitted_totals(owner, 5)
            .await
            .map_err(repo_error)?;
        if totals.is_empty() {
            return Ok(BudgetSuggestion {
                suggested_budget_idr: None,
                based_on: 0,
            });
        }
        let based_on = totals.len();
        let sum: i64 = totals.iter().map(|t| t.as_i64()).sum();
        let average =
            Idr::try_from(sum / based_on as i64).map_err(|e| AppError::internal(e.to_string()))?;
        Ok(BudgetSuggestion {
            suggested_budget_idr: Some(average.round_to_thousand()),
            based_on,
        })
    }

    async fn load_prep(&self, id: Uuid) -> Result<MealPrep> {
        self.repo
            .find(id)
            .await
            .map_err(repo_error)?
            .ok_or_else(|| {
                AppError::not_found("PREP_NOT_FOUND", format!("meal prep {id} not found"))
            })
    }

    async fn invalidate(&self, prep_id: Uuid) {
        if let Err(e) = self.cache.delete(&cache_key(prep_id)).await {
            tracing::warn!(error = %e, "could not invalidate cached meal prep");
        }
    }
}

fn cache_key(prep_id: Uuid) -> String {
    format!("cache:{prep_id}")
}

fn repo_error(error: RepositoryError) -> AppError {
    AppError::internal(error.to_string())
}

fn is_over_budget(budget: Option<Idr>, cost: Idr) -> bool {
    budget.is_some_and(|b| cost.as_i64() > b.as_i64() / 7)
}

fn sum_days(days: &[MealPrepDay]) -> Result<Idr> {
    days.iter()
        .try_fold(Idr::ZERO, |total, day| {
            total.checked_add(day.estimated_cost)
        })
        .ok_or_else(|| AppError::internal("estimated total overflowed i64"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use chrono::NaiveDate;
    use mealprep_domain::{
        Ingredient, IngredientCategory, IngredientPrice, Recipe, RecipeIngredient, Unit,
    };

    use crate::repositories::testing::{
        CountingCache, FailingCache, InMemoryCache, InMemoryRepositories,
    };

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn week_start() -> NaiveDate {
        date(2026, 12, 10)
    }

    fn test_config() -> Arc<AppConfig> {
        Arc::new(
            AppConfig::parse([
                ("DATABASE_URL", "postgres://localhost/db"),
                ("REDIS_URL", "redis://localhost"),
            ])
            .unwrap(),
        )
    }

    fn build() -> (
        MealPrepService<InMemoryRepositories, InMemoryCache>,
        Arc<InMemoryRepositories>,
        Arc<InMemoryCache>,
    ) {
        let repo = Arc::new(InMemoryRepositories::default());
        let cache = Arc::new(InMemoryCache::default());
        let service = MealPrepService::new(repo.clone(), cache.clone(), test_config());
        (service, repo, cache)
    }

    fn sample_prep(status: MealPrepStatus, budget: Option<i64>) -> MealPrep {
        MealPrep {
            id: Uuid::new_v4(),
            owner: "owner".into(),
            week_start: week_start(),
            budget: budget.map(|b| Idr::try_from(b).unwrap()),
            status,
            estimated_total: Idr::ZERO,
            created_at: Utc::now().naive_utc(),
            submitted_at: None,
        }
    }

    fn sample_day(prep_id: Uuid, date: NaiveDate, status: DayStatus, cost: i64) -> MealPrepDay {
        MealPrepDay {
            id: Uuid::new_v4(),
            meal_prep_id: prep_id,
            day_date: date,
            recipe_id: Some(Uuid::new_v4()),
            status,
            estimated_cost: Idr::try_from(cost).unwrap(),
            over_budget: false,
        }
    }

    async fn seed_ingredient(repo: &InMemoryRepositories, id: Uuid, price: i64) {
        repo.insert_ingredient(&Ingredient {
            id,
            name: format!("ingredient-{id}"),
            category: IngredientCategory::Vegetable,
            unit: Unit::Gram,
            available: true,
            region: "id".into(),
        })
        .await
        .unwrap();
        repo.insert_price(&IngredientPrice {
            id: Uuid::new_v4(),
            ingredient_id: id,
            price: Idr::try_from(price).unwrap(),
            effective_from: Utc::now().naive_utc(),
        })
        .await
        .unwrap();
    }

    async fn seed_recipe(
        repo: &InMemoryRepositories,
        recipe_id: Uuid,
        name: &str,
        ingredient_id: Uuid,
        quantity: i32,
    ) {
        repo.recipes.lock().unwrap().push(Recipe {
            id: recipe_id,
            name: name.into(),
            description: String::new(),
            tags: vec![],
        });
        repo.recipe_ingredients.lock().unwrap().insert(
            recipe_id,
            vec![RecipeIngredient {
                recipe_id,
                ingredient_id,
                quantity,
            }],
        );
    }

    #[tokio::test]
    async fn submit_rejects_incomplete_menu() {
        let (service, repo, _cache) = build();
        let prep = sample_prep(MealPrepStatus::MenuGenerated, None);
        repo.preps.lock().unwrap().insert(prep.id, prep.clone());
        let days: Vec<MealPrepDay> = (0..7)
            .map(|i| {
                let status = if i < 6 {
                    DayStatus::Chosen
                } else {
                    DayStatus::Proposed
                };
                sample_day(prep.id, week_start() + Duration::days(i), status, 1_000)
            })
            .collect();
        repo.days.lock().unwrap().insert(prep.id, days);

        let error = service.submit(prep.id).await.unwrap_err();
        assert_eq!(error.status, StatusCode::CONFLICT);
        assert_eq!(error.code, "INCOMPLETE_MENU");
    }

    #[tokio::test]
    async fn price_change_after_initiation_does_not_change_estimate() {
        let (service, repo, _cache) = build();
        let ingredient = Uuid::new_v4();
        seed_ingredient(&repo, ingredient, 1_000).await;
        let recipe = Uuid::new_v4();
        seed_recipe(&repo, recipe, "nasi goreng", ingredient, 1).await;

        let prep = service
            .initiate(InitiateInput {
                owner: "owner".into(),
                week_start: week_start(),
                budget: None,
                region: "id".into(),
            })
            .await
            .unwrap();

        repo.insert_price(&IngredientPrice {
            id: Uuid::new_v4(),
            ingredient_id: ingredient,
            price: Idr::try_from(5_000).unwrap(),
            effective_from: Utc::now().naive_utc() + Duration::hours(1),
        })
        .await
        .unwrap();

        let days = service.generate(prep.id).await.unwrap();
        assert_eq!(days.len(), 7);
        assert!(days.iter().all(|d| d.estimated_cost.as_i64() == 1_000));
    }

    #[tokio::test]
    async fn set_budget_after_submit_keeps_status_and_recomputes() {
        let (service, repo, _cache) = build();
        let mut prep = sample_prep(MealPrepStatus::Submitted, Some(70_000));
        prep.estimated_total = Idr::try_from(14_000).unwrap();
        prep.submitted_at = Some(Utc::now().naive_utc());
        repo.preps.lock().unwrap().insert(prep.id, prep.clone());
        let days: Vec<MealPrepDay> = (0..7)
            .map(|i| {
                sample_day(
                    prep.id,
                    week_start() + Duration::days(i),
                    DayStatus::Chosen,
                    2_000,
                )
            })
            .collect();
        repo.days.lock().unwrap().insert(prep.id, days);

        let updated = service
            .set_budget(prep.id, Idr::try_from(7_000).unwrap())
            .await
            .unwrap();
        assert_eq!(updated.status, MealPrepStatus::Submitted);
        assert_eq!(updated.estimated_total.as_i64(), 14_000);
        let stored = repo.days.lock().unwrap().get(&prep.id).cloned().unwrap();
        assert!(stored.iter().all(|d| d.over_budget));
    }

    #[tokio::test]
    async fn suggest_budget_averages_last_five_and_rounds() {
        let (service, repo, _cache) = build();
        for (i, total) in [1_000i64, 2_000, 3_000].into_iter().enumerate() {
            let mut prep = sample_prep(MealPrepStatus::Submitted, None);
            prep.estimated_total = Idr::try_from(total).unwrap();
            prep.submitted_at = Some(Utc::now().naive_utc() + Duration::minutes(i as i64));
            repo.preps.lock().unwrap().insert(prep.id, prep);
        }

        let suggestion = service.suggest_budget("owner").await.unwrap();
        assert_eq!(
            suggestion.suggested_budget_idr,
            Some(Idr::try_from(2_000).unwrap())
        );
        assert_eq!(suggestion.based_on, 3);

        let empty = service.suggest_budget("nobody").await.unwrap();
        assert_eq!(empty.suggested_budget_idr, None);
        assert_eq!(empty.based_on, 0);
    }

    #[tokio::test]
    async fn concurrent_generate_produces_seven_days() {
        let (service, repo, _cache) = build();
        let ingredient = Uuid::new_v4();
        seed_ingredient(&repo, ingredient, 1_000).await;
        seed_recipe(&repo, Uuid::new_v4(), "nasi goreng", ingredient, 1).await;
        let prep = service
            .initiate(InitiateInput {
                owner: "owner".into(),
                week_start: week_start(),
                budget: None,
                region: "id".into(),
            })
            .await
            .unwrap();

        let (first, second) = tokio::join!(service.generate(prep.id), service.generate(prep.id));
        assert!(first.is_ok());
        assert!(second.is_ok());
        assert_eq!(repo.insert_days_count(), 1, "two callers, one insert");
        let rows = repo.find_days(prep.id).await.unwrap();
        assert_eq!(rows.len(), 7);
    }

    #[tokio::test]
    async fn sum_overflow_returns_error_instead_of_silent_zero() {
        let (service, repo, _cache) = build();
        let prep = sample_prep(MealPrepStatus::MenuGenerated, None);
        repo.preps.lock().unwrap().insert(prep.id, prep.clone());
        let days: Vec<MealPrepDay> = (0..7)
            .map(|i| {
                sample_day(
                    prep.id,
                    week_start() + Duration::days(i),
                    DayStatus::Chosen,
                    i64::MAX,
                )
            })
            .collect();
        repo.days.lock().unwrap().insert(prep.id, days);

        let error = service.submit(prep.id).await.unwrap_err();
        assert_eq!(error.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(error.code, "INTERNAL");
    }

    #[tokio::test]
    async fn generate_heals_stale_status_when_menu_exists() {
        let (service, repo, _cache) = build();
        let prep = sample_prep(MealPrepStatus::Draft, None);
        repo.preps.lock().unwrap().insert(prep.id, prep.clone());
        repo.days.lock().unwrap().insert(
            prep.id,
            (0..7)
                .map(|i| {
                    sample_day(
                        prep.id,
                        week_start() + Duration::days(i),
                        DayStatus::Proposed,
                        1_000,
                    )
                })
                .collect(),
        );

        let days = service.generate(prep.id).await.unwrap();
        assert_eq!(days.len(), 7);
        let stored = repo.preps.lock().unwrap().get(&prep.id).cloned().unwrap();
        assert_eq!(stored.status, MealPrepStatus::MenuGenerated);
        assert_eq!(stored.estimated_total.as_i64(), 7_000);
    }

    #[tokio::test]
    async fn detail_uses_cache_then_invalidates_on_mutation() {
        let repo = Arc::new(InMemoryRepositories::default());
        let cache = Arc::new(CountingCache::default());
        let service = MealPrepService::new(repo.clone(), cache.clone(), test_config());
        let prep = sample_prep(MealPrepStatus::Draft, None);
        repo.preps.lock().unwrap().insert(prep.id, prep.clone());
        let days: Vec<MealPrepDay> = (0..7)
            .map(|i| {
                sample_day(
                    prep.id,
                    week_start() + Duration::days(i),
                    DayStatus::Proposed,
                    1_000,
                )
            })
            .collect();
        repo.days.lock().unwrap().insert(prep.id, days);

        service.detail(prep.id).await.unwrap();
        service.detail(prep.id).await.unwrap();
        assert_eq!(
            repo.find_days_count(),
            1,
            "second detail must hit the cache"
        );
        assert_eq!(cache.set_count(), 1);

        service
            .set_budget(prep.id, Idr::try_from(7_000).unwrap())
            .await
            .unwrap();
        assert_eq!(cache.delete_count(), 1, "mutation must invalidate detail");
    }

    #[tokio::test]
    async fn detail_survives_cache_failure() {
        let repo = Arc::new(InMemoryRepositories::default());
        let service = MealPrepService::new(repo.clone(), Arc::new(FailingCache), test_config());
        let prep = sample_prep(MealPrepStatus::Draft, None);
        repo.preps.lock().unwrap().insert(prep.id, prep.clone());

        let detail = service.detail(prep.id).await.unwrap();
        assert_eq!(detail.prep.id, prep.id);
        assert_eq!(detail.days.len(), 0);
    }

    #[tokio::test]
    async fn idempotency_lease_blocks_duplicate_generate() {
        let repo = Arc::new(InMemoryRepositories::default());
        let cache = Arc::new(InMemoryCache::default());
        let service = MealPrepService::new(repo.clone(), cache.clone(), test_config());
        let prep = sample_prep(MealPrepStatus::Draft, None);
        repo.preps.lock().unwrap().insert(prep.id, prep.clone());
        cache
            .leases
            .lock()
            .unwrap()
            .insert(format!("generation:{}", prep.id));

        let error = service.generate(prep.id).await.unwrap_err();
        assert_eq!(error.status, StatusCode::CONFLICT);
        assert_eq!(error.code, "GENERATION_IN_PROGRESS");
        assert_eq!(repo.insert_days_count(), 0, "must not score while leased");
    }

    #[tokio::test]
    async fn choose_unknown_recipe_returns_404() {
        let (service, repo, _cache) = build();
        let prep = sample_prep(MealPrepStatus::MenuGenerated, None);
        repo.preps.lock().unwrap().insert(prep.id, prep.clone());
        repo.days.lock().unwrap().insert(
            prep.id,
            vec![sample_day(
                prep.id,
                week_start(),
                DayStatus::Proposed,
                1_000,
            )],
        );

        let error = service
            .choose(prep.id, week_start(), Uuid::new_v4())
            .await
            .unwrap_err();
        assert_eq!(error.status, StatusCode::NOT_FOUND);
        assert_eq!(error.code, "RECIPE_NOT_FOUND");
    }
}
