//! SQLx implementations of the domain ports. All queries are runtime-checked
//! (`query`/`query_as`) so `cargo check` needs no live database.

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use mealprep_domain::{
    DayStatus, Idr, Ingredient, IngredientCategory, IngredientPrice, IngredientRepository,
    IngredientSnapshot, MealPrep, MealPrepDay, MealPrepFilter, MealPrepRepository, MealPrepStatus,
    Recipe, RecipeIngredient, RecipeRepository, RepositoryError, Unit,
};
use sqlx::PgPool;
use uuid::Uuid;

fn db_err(e: sqlx::Error) -> RepositoryError {
    RepositoryError::Unexpected(e.to_string())
}

fn bad_value(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Unexpected(e.to_string())
}

fn to_utc(ts: NaiveDateTime) -> DateTime<Utc> {
    DateTime::from_naive_utc_and_offset(ts, Utc)
}

fn idr(value: i64) -> Result<Idr, RepositoryError> {
    Idr::try_from(value).map_err(bad_value)
}

#[derive(sqlx::FromRow)]
struct IngredientRow {
    id: Uuid,
    name: String,
    category: String,
    unit: String,
    available: bool,
    region: String,
}

impl TryFrom<IngredientRow> for Ingredient {
    type Error = RepositoryError;

    fn try_from(r: IngredientRow) -> Result<Self, Self::Error> {
        Ok(Ingredient {
            id: r.id,
            name: r.name,
            category: IngredientCategory::try_from(r.category.as_str()).map_err(bad_value)?,
            unit: Unit::try_from(r.unit.as_str()).map_err(bad_value)?,
            available: r.available,
            region: r.region,
        })
    }
}

#[derive(sqlx::FromRow)]
struct SnapshotRow {
    ingredient_id: Uuid,
    name: String,
    unit: String,
    price_per_unit_idr: i64,
}

impl TryFrom<SnapshotRow> for IngredientSnapshot {
    type Error = RepositoryError;

    fn try_from(r: SnapshotRow) -> Result<Self, Self::Error> {
        Ok(IngredientSnapshot {
            ingredient_id: r.ingredient_id,
            name: r.name,
            unit: Unit::try_from(r.unit.as_str()).map_err(bad_value)?,
            price: idr(r.price_per_unit_idr)?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct MealPrepRow {
    id: Uuid,
    owner: String,
    week_start: NaiveDate,
    budget_idr: Option<i64>,
    status: String,
    estimated_total_idr: i64,
    created_at: DateTime<Utc>,
    submitted_at: Option<DateTime<Utc>>,
}

impl TryFrom<MealPrepRow> for MealPrep {
    type Error = RepositoryError;

    fn try_from(r: MealPrepRow) -> Result<Self, Self::Error> {
        Ok(MealPrep {
            id: r.id,
            owner: r.owner,
            week_start: r.week_start,
            budget: r.budget_idr.map(idr).transpose()?,
            status: MealPrepStatus::try_from(r.status.as_str()).map_err(bad_value)?,
            estimated_total: idr(r.estimated_total_idr)?,
            created_at: r.created_at.naive_utc(),
            submitted_at: r.submitted_at.map(|t| t.naive_utc()),
        })
    }
}

#[derive(sqlx::FromRow)]
struct DayRow {
    id: Uuid,
    meal_prep_id: Uuid,
    day_date: NaiveDate,
    recipe_id: Option<Uuid>,
    status: String,
    estimated_cost_idr: i64,
    over_budget: bool,
}

impl TryFrom<DayRow> for MealPrepDay {
    type Error = RepositoryError;

    fn try_from(r: DayRow) -> Result<Self, Self::Error> {
        Ok(MealPrepDay {
            id: r.id,
            meal_prep_id: r.meal_prep_id,
            day_date: r.day_date,
            recipe_id: r.recipe_id,
            status: DayStatus::try_from(r.status.as_str()).map_err(bad_value)?,
            estimated_cost: idr(r.estimated_cost_idr)?,
            over_budget: r.over_budget,
        })
    }
}

#[derive(sqlx::FromRow)]
struct RecipeRow {
    id: Uuid,
    name: String,
    description: String,
    tags: Vec<String>,
}

#[derive(sqlx::FromRow)]
struct RecipeIngredientRow {
    recipe_id: Uuid,
    ingredient_id: Uuid,
    quantity: i32,
}

/// The PostgreSQL-backed store, implementing every repository port.
#[derive(Clone)]
pub struct SqlxRepositories {
    pool: PgPool,
}

impl SqlxRepositories {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

const PREP_COLUMNS: &str = "id, owner, week_start, budget_idr, status, estimated_total_idr, \
                            created_at, submitted_at";

impl MealPrepRepository for SqlxRepositories {
    async fn insert(&self, prep: &MealPrep) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO meal_preps \
             (id, owner, week_start, budget_idr, status, estimated_total_idr, created_at, submitted_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(prep.id)
        .bind(&prep.owner)
        .bind(prep.week_start)
        .bind(prep.budget.map(Idr::as_i64))
        .bind(prep.status.as_str())
        .bind(prep.estimated_total.as_i64())
        .bind(to_utc(prep.created_at))
        .bind(prep.submitted_at.map(to_utc))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn find(&self, id: Uuid) -> Result<Option<MealPrep>, RepositoryError> {
        let row = sqlx::query_as::<_, MealPrepRow>(&format!(
            "SELECT {PREP_COLUMNS} FROM meal_preps WHERE id = $1"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_err)?;
        row.map(MealPrep::try_from).transpose()
    }

    async fn insert_snapshot(
        &self,
        prep_id: Uuid,
        items: &[IngredientSnapshot],
    ) -> Result<(), RepositoryError> {
        // One transaction so a half-written snapshot is never visible.
        let mut tx = self.pool.begin().await.map_err(db_err)?;
        for item in items {
            sqlx::query(
                "INSERT INTO meal_prep_ingredients \
                 (meal_prep_id, ingredient_id, name_snapshot, unit_snapshot, price_snapshot_idr) \
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(prep_id)
            .bind(item.ingredient_id)
            .bind(&item.name)
            .bind(item.unit.as_str())
            .bind(item.price.as_i64())
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }
        tx.commit().await.map_err(db_err)?;
        Ok(())
    }

    async fn insert_days(
        &self,
        prep_id: Uuid,
        days: &[MealPrepDay],
    ) -> Result<(), RepositoryError> {
        // One transaction so a reader never sees a half-inserted menu.
        let mut tx = self.pool.begin().await.map_err(db_err)?;
        for day in days {
            sqlx::query(
                "INSERT INTO meal_prep_days \
                 (id, meal_prep_id, day_date, recipe_id, status, estimated_cost_idr, over_budget) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7) \
                 ON CONFLICT (meal_prep_id, day_date) DO NOTHING",
            )
            .bind(day.id)
            .bind(prep_id)
            .bind(day.day_date)
            .bind(day.recipe_id)
            .bind(day.status.as_str())
            .bind(day.estimated_cost.as_i64())
            .bind(day.over_budget)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }
        tx.commit().await.map_err(db_err)?;
        Ok(())
    }

    async fn find_days(&self, prep_id: Uuid) -> Result<Vec<MealPrepDay>, RepositoryError> {
        let rows = sqlx::query_as::<_, DayRow>(
            "SELECT id, meal_prep_id, day_date, recipe_id, status, estimated_cost_idr, over_budget \
             FROM meal_prep_days WHERE meal_prep_id = $1 ORDER BY day_date",
        )
        .bind(prep_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.into_iter().map(MealPrepDay::try_from).collect()
    }

    async fn find_snapshot(
        &self,
        prep_id: Uuid,
    ) -> Result<Vec<IngredientSnapshot>, RepositoryError> {
        let rows = sqlx::query_as::<_, SnapshotRow>(
            "SELECT ingredient_id, name_snapshot AS name, unit_snapshot AS unit, \
             price_snapshot_idr AS price_per_unit_idr \
             FROM meal_prep_ingredients WHERE meal_prep_id = $1 ORDER BY name_snapshot",
        )
        .bind(prep_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.into_iter().map(IngredientSnapshot::try_from).collect()
    }

    async fn update_day(&self, day: &MealPrepDay) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE meal_prep_days SET recipe_id = $2, status = $3, estimated_cost_idr = $4, \
             over_budget = $5, chosen_at = CASE WHEN $3 = 'chosen' THEN now() ELSE chosen_at END \
             WHERE id = $1",
        )
        .bind(day.id)
        .bind(day.recipe_id)
        .bind(day.status.as_str())
        .bind(day.estimated_cost.as_i64())
        .bind(day.over_budget)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn update_estimate(&self, id: Uuid, total: Idr) -> Result<(), RepositoryError> {
        sqlx::query("UPDATE meal_preps SET estimated_total_idr = $2 WHERE id = $1")
            .bind(id)
            .bind(total.as_i64())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn update_budget(
        &self,
        id: Uuid,
        budget: Idr,
        total: Idr,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE meal_preps SET budget_idr = $2, estimated_total_idr = $3 WHERE id = $1",
        )
        .bind(id)
        .bind(budget.as_i64())
        .bind(total.as_i64())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn mark_menu_generated(&self, id: Uuid, total: Idr) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE meal_preps SET status = 'menu_generated', estimated_total_idr = $2 \
             WHERE id = $1 AND status <> 'submitted'",
        )
        .bind(id)
        .bind(total.as_i64())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn mark_submitted(
        &self,
        id: Uuid,
        total: Idr,
        submitted_at: NaiveDateTime,
    ) -> Result<bool, RepositoryError> {
        let result = sqlx::query(
            "UPDATE meal_preps SET status = 'submitted', submitted_at = $2, estimated_total_idr = $3 \
             WHERE id = $1 AND status <> 'submitted'",
        )
        .bind(id)
        .bind(to_utc(submitted_at))
        .bind(total.as_i64())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(result.rows_affected() == 1)
    }

    async fn list(&self, filter: &MealPrepFilter) -> Result<Vec<MealPrep>, RepositoryError> {
        let mut qb = sqlx::QueryBuilder::<sqlx::Postgres>::new(format!(
            "SELECT {PREP_COLUMNS} FROM meal_preps WHERE 1 = 1"
        ));
        if let Some(owner) = &filter.owner {
            qb.push(" AND owner = ").push_bind(owner);
        }
        if let Some(from) = filter.from {
            qb.push(" AND week_start >= ").push_bind(from);
        }
        if let Some(to) = filter.to {
            qb.push(" AND week_start <= ").push_bind(to);
        }
        if let Some(status) = filter.status {
            qb.push(" AND status = ").push_bind(status.as_str());
        }
        qb.push(" ORDER BY week_start DESC, created_at DESC LIMIT ")
            .push_bind(filter.limit)
            .push(" OFFSET ")
            .push_bind(filter.offset);
        let rows = qb
            .build_query_as::<MealPrepRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.into_iter().map(MealPrep::try_from).collect()
    }

    async fn submitted_totals(&self, owner: &str, limit: i64) -> Result<Vec<Idr>, RepositoryError> {
        let rows: Vec<(i64,)> = sqlx::query_as(
            "SELECT estimated_total_idr FROM meal_preps \
             WHERE owner = $1 AND status = 'submitted' \
             ORDER BY submitted_at DESC LIMIT $2",
        )
        .bind(owner)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.into_iter().map(|(v,)| idr(v)).collect()
    }
}

impl IngredientRepository for SqlxRepositories {
    async fn available_snapshot(
        &self,
        region: &str,
    ) -> Result<Vec<IngredientSnapshot>, RepositoryError> {
        let rows = sqlx::query_as::<_, SnapshotRow>(
            "SELECT i.id AS ingredient_id, i.name, i.unit, p.price_per_unit_idr \
             FROM ingredients i \
             JOIN LATERAL ( \
                 SELECT price_per_unit_idr FROM ingredient_prices ip \
                 WHERE ip.ingredient_id = i.id \
                 ORDER BY ip.effective_from DESC, ip.id DESC LIMIT 1 \
             ) p ON TRUE \
             WHERE i.available AND i.region = $1",
        )
        .bind(region)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.into_iter().map(IngredientSnapshot::try_from).collect()
    }

    async fn insert_ingredient(&self, ingredient: &Ingredient) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO ingredients (id, name, category, unit, available, region) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, category = EXCLUDED.category, \
             unit = EXCLUDED.unit, available = EXCLUDED.available, region = EXCLUDED.region",
        )
        .bind(ingredient.id)
        .bind(&ingredient.name)
        .bind(ingredient.category.as_str())
        .bind(ingredient.unit.as_str())
        .bind(ingredient.available)
        .bind(&ingredient.region)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn insert_price(&self, price: &IngredientPrice) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO ingredient_prices (id, ingredient_id, price_per_unit_idr, effective_from) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(price.id)
        .bind(price.ingredient_id)
        .bind(price.price.as_i64())
        .bind(to_utc(price.effective_from))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn list_ingredients(&self) -> Result<Vec<Ingredient>, RepositoryError> {
        let rows = sqlx::query_as::<_, IngredientRow>(
            "SELECT id, name, category, unit, available, region FROM ingredients ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.into_iter().map(Ingredient::try_from).collect()
    }
}

impl RecipeRepository for SqlxRepositories {
    async fn list_recipes(&self) -> Result<Vec<Recipe>, RepositoryError> {
        let rows = sqlx::query_as::<_, RecipeRow>(
            "SELECT id, name, description, tags FROM recipes ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|r| Recipe {
                id: r.id,
                name: r.name,
                description: r.description,
                tags: r.tags,
            })
            .collect())
    }

    async fn ingredients_for(
        &self,
        recipe_id: Uuid,
    ) -> Result<Vec<RecipeIngredient>, RepositoryError> {
        let rows = sqlx::query_as::<_, RecipeIngredientRow>(
            "SELECT recipe_id, ingredient_id, quantity FROM recipe_ingredients \
             WHERE recipe_id = $1",
        )
        .bind(recipe_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|r| RecipeIngredient {
                recipe_id: r.recipe_id,
                ingredient_id: r.ingredient_id,
                quantity: r.quantity,
            })
            .collect())
    }
}

#[cfg(all(test, feature = "integration"))]
mod tests {
    use chrono::{NaiveDate, Utc};
    use mealprep_domain::{
        Idr, Ingredient, IngredientCategory, IngredientPrice, MealPrep, MealPrepRepository,
        MealPrepStatus, Unit,
    };
    use sqlx::PgPool;
    use uuid::Uuid;

    use crate::repositories::sqlx::SqlxRepositories;
    use mealprep_domain::IngredientRepository;

    #[sqlx::test]
    async fn latest_price_breaks_ties_by_id(pool: PgPool) {
        let repo = SqlxRepositories::new(pool);
        let ing = Ingredient {
            id: Uuid::new_v4(),
            name: "bayam".into(),
            category: IngredientCategory::Vegetable,
            unit: Unit::Gram,
            available: true,
            region: "id".into(),
        };
        repo.insert_ingredient(&ing).await.unwrap();
        let ts = Utc::now().naive_utc();
        repo.insert_price(&IngredientPrice {
            id: Uuid::from_u128(1),
            ingredient_id: ing.id,
            price: Idr::try_from(20).unwrap(),
            effective_from: ts,
        })
        .await
        .unwrap();
        repo.insert_price(&IngredientPrice {
            id: Uuid::from_u128(2),
            ingredient_id: ing.id,
            price: Idr::try_from(25).unwrap(),
            effective_from: ts,
        })
        .await
        .unwrap();
        let snap = repo.available_snapshot("id").await.unwrap();
        assert_eq!(
            snap.iter()
                .find(|s| s.ingredient_id == ing.id)
                .unwrap()
                .price
                .as_i64(),
            25
        );
    }

    #[sqlx::test]
    async fn mark_submitted_is_conditional(pool: PgPool) {
        let repo = SqlxRepositories::new(pool);
        let prep = MealPrep {
            id: Uuid::new_v4(),
            owner: "owner".into(),
            week_start: NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(),
            budget: None,
            status: MealPrepStatus::MenuGenerated,
            estimated_total: Idr::ZERO,
            created_at: Utc::now().naive_utc(),
            submitted_at: None,
        };
        repo.insert(&prep).await.unwrap();
        let now = Utc::now().naive_utc();
        assert!(repo.mark_submitted(prep.id, Idr::ZERO, now).await.unwrap());
        assert!(
            !repo.mark_submitted(prep.id, Idr::ZERO, now).await.unwrap(),
            "second submit must report the conflict"
        );
    }
}
