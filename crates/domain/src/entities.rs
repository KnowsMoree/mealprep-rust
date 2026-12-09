//! Entities and value objects. Pure data: no database or HTTP knowledge.

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::Idr;

/// A stored text value that does not match any variant of an enum.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown value {0:?}")]
pub struct UnknownValue(pub String);

/// Generate `as_str`, `Display` and `TryFrom<&str>` for an enum whose SQL
/// representation is the lowercase variant name.
macro_rules! string_enum {
    ($ty:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $ty {
            pub fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }

        impl std::fmt::Display for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl TryFrom<&str> for $ty {
            type Error = UnknownValue;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    other => Err(UnknownValue(other.to_owned())),
                }
            }
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Piece,
    Gram,
    Ml,
}
string_enum!(Unit { Piece => "piece", Gram => "gram", Ml => "ml" });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IngredientCategory {
    Vegetable,
    Protein,
    Carb,
    Spice,
    Other,
}
string_enum!(IngredientCategory {
    Vegetable => "vegetable",
    Protein => "protein",
    Carb => "carb",
    Spice => "spice",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MealPrepStatus {
    Draft,
    MenuGenerated,
    Submitted,
}
string_enum!(MealPrepStatus {
    Draft => "draft",
    MenuGenerated => "menu_generated",
    Submitted => "submitted",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DayStatus {
    Proposed,
    Chosen,
}
string_enum!(DayStatus { Proposed => "proposed", Chosen => "chosen" });

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ingredient {
    pub id: Uuid,
    pub name: String,
    pub category: IngredientCategory,
    pub unit: Unit,
    pub available: bool,
    pub region: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngredientPrice {
    pub ingredient_id: Uuid,
    pub price: Idr,
    pub effective_from: NaiveDateTime,
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeIngredient {
    pub recipe_id: Uuid,
    pub ingredient_id: Uuid,
    pub quantity: i32,
}

/// Price of one ingredient as it was at initiation, so estimates stay stable
/// when the price catalog changes later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngredientSnapshot {
    pub ingredient_id: Uuid,
    pub name: String,
    pub unit: Unit,
    pub price: Idr,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MealPrep {
    pub id: Uuid,
    pub owner: String,
    pub week_start: NaiveDate,
    pub budget: Option<Idr>,
    pub status: MealPrepStatus,
    pub estimated_total: Idr,
    pub created_at: NaiveDateTime,
    pub submitted_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MealPrepDay {
    pub id: Uuid,
    pub meal_prep_id: Uuid,
    pub day_date: NaiveDate,
    pub recipe_id: Option<Uuid>,
    pub status: DayStatus,
    pub estimated_cost: Idr,
    pub over_budget: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MealPrepDetail {
    pub prep: MealPrep,
    pub days: Vec<MealPrepDay>,
    pub snapshot: Vec<IngredientSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MealPrepFilter {
    pub owner: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub status: Option<MealPrepStatus>,
    pub limit: i64,
    pub offset: i64,
}

impl Default for MealPrepFilter {
    fn default() -> Self {
        Self {
            owner: None,
            from: None,
            to: None,
            status: None,
            limit: 50,
            offset: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetSuggestion {
    pub suggested_budget_idr: Option<Idr>,
    pub based_on: usize,
}
