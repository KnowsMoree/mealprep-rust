use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Router;
use common_errors::Result;
use mealprep_domain::{Ingredient, Recipe};
use uuid::Uuid;

use super::dto::{AddPriceRequest, CreateIngredientRequest};
use super::{AppCache, AppRepositories, AppState};

pub async fn list_ingredients<R, C>(
    State(state): State<AppState<R, C>>,
) -> Result<Json<Vec<Ingredient>>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    Ok(Json(state.service.ingredients().await?))
}

pub async fn create_ingredient<R, C>(
    State(state): State<AppState<R, C>>,
    Json(request): Json<CreateIngredientRequest>,
) -> Result<(StatusCode, Json<Ingredient>)>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    let ingredient = request.into_ingredient();
    state.service.add_ingredient(ingredient.clone()).await?;
    Ok((StatusCode::CREATED, Json(ingredient)))
}

pub async fn add_price<R, C>(
    State(state): State<AppState<R, C>>,
    Path(id): Path<Uuid>,
    Json(request): Json<AddPriceRequest>,
) -> Result<StatusCode>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    state.service.add_price(request.into_price(id)?).await?;
    Ok(StatusCode::CREATED)
}

pub async fn list_recipes<R, C>(
    State(state): State<AppState<R, C>>,
) -> Result<Json<Vec<Recipe>>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    Ok(Json(state.service.recipes().await?))
}

/// Register the catalog routes.
pub fn router<R, C>(state: AppState<R, C>) -> Router
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    use axum::routing::{get, post};

    Router::new()
        .route(
            "/api/v1/ingredients",
            get(list_ingredients).post(create_ingredient),
        )
        .route("/api/v1/ingredients/{id}/prices", post(add_price))
        .route("/api/v1/recipes", get(list_recipes))
        .with_state(state)
}
