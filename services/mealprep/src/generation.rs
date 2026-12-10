//! Pure menu generation: cost estimation and seven-day proposal scoring.
//! No I/O here, so it is cheap to unit test.

pub mod coordinator;

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use mealprep_domain::{DayStatus, Idr, IngredientSnapshot, MealPrepDay, Recipe, RecipeIngredient};
use uuid::Uuid;

/// Why a menu could not be proposed.
#[derive(Debug, thiserror::Error)]
pub enum GenerationError {
    #[error("no recipe can be made from the available ingredients")]
    NoFeasibleRecipe,
}

/// Cost of a recipe from the frozen snapshot. `None` when any required
/// ingredient is missing (unavailable at initiation).
pub fn estimate_cost(
    requirements: &[RecipeIngredient],
    snapshot: &[IngredientSnapshot],
) -> Option<Idr> {
    let mut total = Idr::ZERO;
    for requirement in requirements {
        let item = snapshot
            .iter()
            .find(|s| s.ingredient_id == requirement.ingredient_id)?;
        total = total.checked_add(item.price.checked_mul(requirement.quantity)?)?;
    }
    Some(total)
}

#[derive(Debug, Clone)]
struct Candidate {
    recipe_id: Uuid,
    name: String,
    cost: Idr,
}

/// Propose one meal per day: feasible recipes only (all ingredients in the
/// snapshot), unused recipes preferred, cheapest within the daily budget
/// preferred, and the cheapest feasible recipe marked over budget when
/// nothing fits. Deterministic: cost first, then recipe name.
pub fn propose_menu(
    recipes: &[Recipe],
    requirements: &HashMap<Uuid, Vec<RecipeIngredient>>,
    snapshot: &[IngredientSnapshot],
    days: &[NaiveDate],
    budget: Option<Idr>,
) -> Result<Vec<MealPrepDay>, GenerationError> {
    let daily_budget = budget.map(|b| b.as_i64() / 7);
    let mut used: HashSet<Uuid> = HashSet::new();
    let mut menu = Vec::with_capacity(days.len());

    for date in days {
        let mut candidates: Vec<Candidate> = recipes
            .iter()
            .filter_map(|recipe| {
                let required = requirements.get(&recipe.id)?;
                let cost = estimate_cost(required, snapshot)?.round_to_thousand();
                Some(Candidate {
                    recipe_id: recipe.id,
                    name: recipe.name.clone(),
                    cost,
                })
            })
            .collect();

        if candidates.is_empty() {
            return Err(GenerationError::NoFeasibleRecipe);
        }
        candidates.sort_by(|a, b| a.cost.cmp(&b.cost).then_with(|| a.name.cmp(&b.name)));

        // Prefer a recipe not used yet this week, but repeat when the week
        // needs more meals than there are feasible recipes.
        let fresh: Vec<&Candidate> = candidates
            .iter()
            .filter(|c| !used.contains(&c.recipe_id))
            .collect();
        let pool: Vec<&Candidate> = if fresh.is_empty() {
            candidates.iter().collect()
        } else {
            fresh
        };

        let within_budget =
            daily_budget.and_then(|daily| pool.iter().find(|c| c.cost.as_i64() <= daily).copied());
        let (chosen, over_budget) = match within_budget {
            Some(c) => (c, false),
            None => (pool[0], daily_budget.is_some()),
        };

        used.insert(chosen.recipe_id);
        menu.push(MealPrepDay {
            id: Uuid::new_v4(),
            // The service stamps the real prep id after proposing.
            meal_prep_id: Uuid::nil(),
            day_date: *date,
            recipe_id: Some(chosen.recipe_id),
            status: DayStatus::Proposed,
            estimated_cost: chosen.cost,
            over_budget,
        });
    }

    Ok(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn estimate_cost_returns_none_for_missing_ingredient() {
        let req = [RecipeIngredient {
            recipe_id: Uuid::nil(),
            ingredient_id: Uuid::new_v4(),
            quantity: 2,
        }];
        assert!(estimate_cost(&req, &[]).is_none());
    }

    #[test]
    fn estimate_cost_does_not_overflow() {
        let id = Uuid::new_v4();
        let req = [RecipeIngredient {
            recipe_id: Uuid::nil(),
            ingredient_id: id,
            quantity: 3,
        }];
        let snapshot = [IngredientSnapshot {
            ingredient_id: id,
            name: "huge".into(),
            unit: mealprep_domain::Unit::Gram,
            price: Idr::try_from(i64::MAX).unwrap(),
        }];
        assert!(estimate_cost(&req, &snapshot).is_none());
    }

    #[test]
    fn propose_menu_respects_availability_and_budget() {
        let available = Uuid::new_v4();
        let unavailable = Uuid::new_v4();
        let snapshot = [IngredientSnapshot {
            ingredient_id: available,
            name: "bayam".into(),
            unit: mealprep_domain::Unit::Gram,
            price: Idr::try_from(1_000).unwrap(),
        }];
        let nasi_goreng = Recipe {
            id: Uuid::new_v4(),
            name: "nasi goreng".into(),
            description: String::new(),
            tags: vec![],
        };
        let ayam_bakar = Recipe {
            id: Uuid::new_v4(),
            name: "ayam bakar".into(),
            description: String::new(),
            tags: vec![],
        };
        let mut requirements = HashMap::new();
        requirements.insert(
            nasi_goreng.id,
            vec![RecipeIngredient {
                recipe_id: nasi_goreng.id,
                ingredient_id: available,
                quantity: 1,
            }],
        );
        requirements.insert(
            ayam_bakar.id,
            vec![RecipeIngredient {
                recipe_id: ayam_bakar.id,
                ingredient_id: unavailable,
                quantity: 1,
            }],
        );
        let week_start = date(2026, 12, 10);
        let days: Vec<NaiveDate> = (0..7)
            .map(|i| week_start + chrono::Duration::days(i))
            .collect();

        let menu = propose_menu(
            &[nasi_goreng.clone(), ayam_bakar],
            &requirements,
            &snapshot,
            &days,
            Some(Idr::try_from(7_000).unwrap()),
        )
        .unwrap();

        assert_eq!(menu.len(), 7);
        for (i, day) in menu.iter().enumerate() {
            assert_eq!(day.recipe_id, Some(nasi_goreng.id));
            assert!(!day.over_budget);
            assert_eq!(day.day_date, week_start + chrono::Duration::days(i as i64));
        }
    }
}
