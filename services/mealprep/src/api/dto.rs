//! HTTP request/response shapes. Domain types are serialized directly where
//! their JSON form is already the contract.

use chrono::{NaiveDate, NaiveDateTime, Utc};
use common_errors::{AppError, Result};
use mealprep_domain::{
    BudgetSuggestion, Idr, Ingredient, IngredientCategory, IngredientPrice, MealPrepFilter,
    MealPrepStatus, Unit,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::service::InitiateInput;

#[derive(Debug, Deserialize)]
pub struct CreateMealPrepRequest {
    pub owner: String,
    pub week_start: NaiveDate,
    pub budget_idr: Option<i64>,
    pub region: Option<String>,
}

impl CreateMealPrepRequest {
    pub fn into_input(self) -> Result<InitiateInput> {
        let budget = self
            .budget_idr
            .map(|b| {
                Idr::try_from(b)
                    .map_err(|_| AppError::bad_request("INVALID_BUDGET", "budget must be >= 0"))
            })
            .transpose()?;
        Ok(InitiateInput {
            owner: self.owner,
            week_start: self.week_start,
            budget,
            region: self.region.unwrap_or_else(|| "id".to_owned()),
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct ChooseRequest {
    pub recipe_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct BudgetRequest {
    pub budget_idr: i64,
}

impl BudgetRequest {
    pub fn into_idr(self) -> Result<Idr> {
        Idr::try_from(self.budget_idr)
            .map_err(|_| AppError::bad_request("INVALID_BUDGET", "budget must be >= 0"))
    }
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub owner: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub status: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

impl ListQuery {
    pub fn into_filter(self) -> Result<MealPrepFilter> {
        let status = self
            .status
            .map(|s| {
                MealPrepStatus::try_from(s.as_str())
                    .map_err(|_| AppError::bad_request("INVALID_STATUS", "unknown status"))
            })
            .transpose()?;
        let limit = self.limit.unwrap_or(50);
        let offset = self.offset.unwrap_or(0);
        if !(1..=200).contains(&limit) || offset < 0 {
            return Err(AppError::bad_request(
                "INVALID_PAGINATION",
                "limit must be between 1 and 200 and offset must be >= 0",
            ));
        }
        Ok(MealPrepFilter {
            owner: self.owner,
            from: self.from,
            to: self.to,
            status,
            limit,
            offset,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct SuggestionQuery {
    pub owner: Option<String>,
}

impl SuggestionQuery {
    pub fn into_owner(self) -> Result<String> {
        self.owner
            .filter(|o| !o.trim().is_empty())
            .ok_or_else(|| AppError::bad_request("INVALID_OWNER", "owner is required"))
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateIngredientRequest {
    pub name: String,
    pub category: IngredientCategory,
    pub unit: Unit,
    pub available: Option<bool>,
    pub region: Option<String>,
}

impl CreateIngredientRequest {
    pub fn into_ingredient(self) -> Ingredient {
        Ingredient {
            id: Uuid::new_v4(),
            name: self.name,
            category: self.category,
            unit: self.unit,
            available: self.available.unwrap_or(true),
            region: self.region.unwrap_or_else(|| "id".to_owned()),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct AddPriceRequest {
    pub price_per_unit_idr: i64,
    pub effective_from: Option<NaiveDateTime>,
}

impl AddPriceRequest {
    pub fn into_price(self, ingredient_id: Uuid) -> Result<IngredientPrice> {
        let price = Idr::try_from(self.price_per_unit_idr)
            .map_err(|_| AppError::bad_request("INVALID_PRICE", "price must be >= 0"))?;
        Ok(IngredientPrice {
            id: Uuid::new_v4(),
            ingredient_id,
            price,
            effective_from: self
                .effective_from
                .unwrap_or_else(|| Utc::now().naive_utc()),
        })
    }
}

#[derive(Debug, Serialize)]
pub struct BudgetSuggestionResponse {
    pub suggested_budget_idr: Option<Idr>,
    pub based_on: usize,
}

impl From<BudgetSuggestion> for BudgetSuggestionResponse {
    fn from(value: BudgetSuggestion) -> Self {
        Self {
            suggested_budget_idr: value.suggested_budget_idr,
            based_on: value.based_on,
        }
    }
}
