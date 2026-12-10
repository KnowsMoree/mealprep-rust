use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Json, Router};
use chrono::NaiveDate;
use common_errors::Result;
use mealprep_domain::{MealPrep, MealPrepDay, MealPrepDetail};
use uuid::Uuid;

use super::dto::{
    BudgetRequest, BudgetSuggestionResponse, ChooseRequest, CreateMealPrepRequest, ListQuery,
    SuggestionQuery,
};
use super::{AppCache, AppRepositories, AppState};

pub async fn create_meal_prep<R, C>(
    State(state): State<AppState<R, C>>,
    Json(request): Json<CreateMealPrepRequest>,
) -> Result<(StatusCode, Json<MealPrep>)>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    let prep = state.service.initiate(request.into_input()?).await?;
    Ok((StatusCode::CREATED, Json(prep)))
}

pub async fn generate_menu<R, C>(
    State(state): State<AppState<R, C>>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<MealPrepDay>>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    Ok(Json(state.service.generate(id).await?))
}

pub async fn get_menu<R, C>(
    State(state): State<AppState<R, C>>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<MealPrepDay>>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    Ok(Json(state.service.detail(id).await?.days))
}

pub async fn choose_day<R, C>(
    State(state): State<AppState<R, C>>,
    Path((id, date)): Path<(Uuid, NaiveDate)>,
    Json(request): Json<ChooseRequest>,
) -> Result<Json<MealPrepDay>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    Ok(Json(
        state.service.choose(id, date, request.recipe_id).await?,
    ))
}

pub async fn submit_meal_prep<R, C>(
    State(state): State<AppState<R, C>>,
    Path(id): Path<Uuid>,
) -> Result<Json<MealPrep>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    Ok(Json(state.service.submit(id).await?))
}

pub async fn set_budget<R, C>(
    State(state): State<AppState<R, C>>,
    Path(id): Path<Uuid>,
    Json(request): Json<BudgetRequest>,
) -> Result<Json<MealPrep>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    Ok(Json(
        state.service.set_budget(id, request.into_idr()?).await?,
    ))
}

pub async fn get_meal_prep<R, C>(
    State(state): State<AppState<R, C>>,
    Path(id): Path<Uuid>,
) -> Result<Json<MealPrepDetail>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    Ok(Json(state.service.detail(id).await?))
}

pub async fn list_meal_preps<R, C>(
    State(state): State<AppState<R, C>>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<MealPrep>>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    Ok(Json(state.service.list(query.into_filter()?).await?))
}

pub async fn budget_suggestion<R, C>(
    State(state): State<AppState<R, C>>,
    Query(query): Query<SuggestionQuery>,
) -> Result<Json<BudgetSuggestionResponse>>
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    let owner = query.into_owner()?;
    Ok(Json(state.service.suggest_budget(&owner).await?.into()))
}

/// Register every meal-prep route. The literal `budget-suggestion` path is
/// registered before `{id}` so it can never be captured as an id.
pub fn router<R, C>(state: AppState<R, C>) -> Router
where
    R: AppRepositories + Send + Sync + 'static,
    C: AppCache + Send + Sync + 'static,
{
    use axum::routing::{get, post, put};

    Router::new()
        .route(
            "/api/v1/meal-preps",
            get(list_meal_preps).post(create_meal_prep),
        )
        .route(
            "/api/v1/meal-preps/budget-suggestion",
            get(budget_suggestion),
        )
        .route("/api/v1/meal-preps/{id}", get(get_meal_prep))
        .route("/api/v1/meal-preps/{id}/menu", get(get_menu))
        .route("/api/v1/meal-preps/{id}/menu/generate", post(generate_menu))
        .route(
            "/api/v1/meal-preps/{id}/days/{date}/choose",
            post(choose_day),
        )
        .route("/api/v1/meal-preps/{id}/submit", post(submit_meal_prep))
        .route("/api/v1/meal-preps/{id}/budget", put(set_budget))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use chrono::Utc;
    use http_body_util::BodyExt;
    use mealprep_domain::{
        Idr, Ingredient, IngredientCategory, IngredientPrice, MealPrep, MealPrepDay, Recipe,
        RecipeIngredient, Unit,
    };
    use serde_json::{Value, json};
    use sqlx::postgres::PgPoolOptions;
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::api::{AppState, router};
    use crate::repositories::testing::{InMemoryCache, InMemoryRepositories};
    use crate::service::MealPrepService;

    use common_config::AppConfig;

    fn test_config() -> Arc<AppConfig> {
        Arc::new(
            AppConfig::parse([
                ("DATABASE_URL", "postgres://localhost/db"),
                ("REDIS_URL", "redis://localhost"),
            ])
            .unwrap(),
        )
    }

    async fn test_app() -> (Router, Arc<InMemoryRepositories>) {
        let repo = Arc::new(InMemoryRepositories::default());
        let cache = Arc::new(InMemoryCache::default());
        let service = Arc::new(MealPrepService::new(repo.clone(), cache, test_config()));
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://user:pass@localhost/db")
            .unwrap();
        (router(AppState::new(service, pool)), repo)
    }

    async fn seed_ingredient_and_recipe(repo: &InMemoryRepositories) {
        let ingredient = Uuid::new_v4();
        mealprep_domain::IngredientRepository::insert_ingredient(
            repo,
            &Ingredient {
                id: ingredient,
                name: "bayam".into(),
                category: IngredientCategory::Vegetable,
                unit: Unit::Gram,
                available: true,
                region: "id".into(),
            },
        )
        .await
        .unwrap();
        mealprep_domain::IngredientRepository::insert_price(
            repo,
            &IngredientPrice {
                id: Uuid::new_v4(),
                ingredient_id: ingredient,
                price: Idr::try_from(1_000).unwrap(),
                effective_from: Utc::now().naive_utc(),
            },
        )
        .await
        .unwrap();
        let recipe = Uuid::new_v4();
        repo.recipes.lock().unwrap().push(Recipe {
            id: recipe,
            name: "nasi goreng".into(),
            description: String::new(),
            tags: vec![],
        });
        repo.recipe_ingredients.lock().unwrap().insert(
            recipe,
            vec![RecipeIngredient {
                recipe_id: recipe,
                ingredient_id: ingredient,
                quantity: 1,
            }],
        );
    }

    async fn call(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        (status, body)
    }

    fn get(uri: &str) -> Request<Body> {
        Request::builder().uri(uri).body(Body::empty()).unwrap()
    }

    fn post(uri: &str, body: Value) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    fn put(uri: &str, body: Value) -> Request<Body> {
        Request::builder()
            .method("PUT")
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    async fn create_prep(app: &Router, budget: Option<i64>) -> MealPrep {
        let (status, body) = call(
            app,
            post(
                "/api/v1/meal-preps",
                json!({"owner": "owner", "week_start": "2026-12-10", "budget_idr": budget}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        serde_json::from_value(body).unwrap()
    }

    #[tokio::test]
    async fn negative_budget_returns_400() {
        let (app, _repo) = test_app().await;
        let (status, body) = call(
            &app,
            post(
                "/api/v1/meal-preps",
                json!({"owner": "owner", "week_start": "2026-12-10", "budget_idr": -1}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "INVALID_BUDGET");
    }

    #[tokio::test]
    async fn full_flow_and_repeat_transitions() {
        let (app, repo) = test_app().await;
        seed_ingredient_and_recipe(&repo).await;

        let prep = create_prep(&app, None).await;
        let (status, body) = call(
            &app,
            post(
                &format!("/api/v1/meal-preps/{}/menu/generate", prep.id),
                json!({}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let days: Vec<MealPrepDay> = serde_json::from_value(body).unwrap();
        assert_eq!(days.len(), 7);

        let (status, body) = call(
            &app,
            post(
                &format!("/api/v1/meal-preps/{}/menu/generate", prep.id),
                json!({}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let again: Vec<MealPrepDay> = serde_json::from_value(body).unwrap();
        assert_eq!(
            again.iter().map(|d| d.id).collect::<Vec<_>>(),
            days.iter().map(|d| d.id).collect::<Vec<_>>()
        );

        for day in &days {
            let (status, body) = call(
                &app,
                post(
                    &format!(
                        "/api/v1/meal-preps/{}/days/{}/choose",
                        prep.id, day.day_date
                    ),
                    json!({"recipe_id": day.recipe_id}),
                ),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }

        let (status, body) = call(
            &app,
            post(&format!("/api/v1/meal-preps/{}/submit", prep.id), json!({})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");

        let (status, body) = call(
            &app,
            post(&format!("/api/v1/meal-preps/{}/submit", prep.id), json!({})),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "ALREADY_SUBMITTED");

        let other = create_prep(&app, None).await;
        call(
            &app,
            post(
                &format!("/api/v1/meal-preps/{}/menu/generate", other.id),
                json!({}),
            ),
        )
        .await;
        let (status, body) = call(
            &app,
            post(
                &format!("/api/v1/meal-preps/{}/submit", other.id),
                json!({}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "INCOMPLETE_MENU");
    }

    #[tokio::test]
    async fn zero_budget_marks_all_days_over_budget() {
        let (app, repo) = test_app().await;
        seed_ingredient_and_recipe(&repo).await;
        let prep = create_prep(&app, Some(0)).await;
        let (status, body) = call(
            &app,
            post(
                &format!("/api/v1/meal-preps/{}/menu/generate", prep.id),
                json!({}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let days: Vec<MealPrepDay> = serde_json::from_value(body).unwrap();
        assert_eq!(days.len(), 7);
        assert!(days.iter().all(|d| d.over_budget));
    }

    #[tokio::test]
    async fn missing_prep_returns_404() {
        let (app, _repo) = test_app().await;
        let (status, body) =
            call(&app, get(&format!("/api/v1/meal-preps/{}", Uuid::new_v4()))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"]["code"], "PREP_NOT_FOUND");
    }

    #[tokio::test]
    async fn budget_suggestion_without_history_is_null() {
        let (app, _repo) = test_app().await;
        let (status, body) = call(
            &app,
            get("/api/v1/meal-preps/budget-suggestion?owner=nobody"),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["suggested_budget_idr"], Value::Null);
        assert_eq!(body["based_on"], 0);
    }

    #[tokio::test]
    async fn budget_update_route_changes_budget() {
        let (app, repo) = test_app().await;
        seed_ingredient_and_recipe(&repo).await;
        let prep = create_prep(&app, Some(70_000)).await;
        let (status, body) = call(
            &app,
            put(
                &format!("/api/v1/meal-preps/{}/budget", prep.id),
                json!({"budget_idr": 7_000}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["budget"], 7_000);

        let (status, body) = call(
            &app,
            put(
                &format!("/api/v1/meal-preps/{}/budget", prep.id),
                json!({"budget_idr": -5}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "INVALID_BUDGET");
    }

    #[tokio::test]
    async fn list_filters_by_owner() {
        let (app, _repo) = test_app().await;
        create_prep(&app, None).await;
        let (status, body) = call(&app, get("/api/v1/meal-preps?owner=owner")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body.as_array().unwrap().len(), 1);

        let (status, body) = call(&app, get("/api/v1/meal-preps?owner=someone-else")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body.as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn negative_pagination_returns_400() {
        let (app, _repo) = test_app().await;
        let (status, body) = call(&app, get("/api/v1/meal-preps?limit=-1")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "INVALID_PAGINATION");

        let (status, body) = call(&app, get("/api/v1/meal-preps?offset=-5")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "INVALID_PAGINATION");
    }

    #[tokio::test]
    async fn add_price_for_unknown_ingredient_returns_404() {
        let (app, _repo) = test_app().await;
        let (status, body) = call(
            &app,
            post(
                &format!("/api/v1/ingredients/{}/prices", Uuid::new_v4()),
                json!({"price_per_unit_idr": 2_000}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"]["code"], "INGREDIENT_NOT_FOUND");
    }

    #[tokio::test]
    async fn budget_suggestion_without_owner_returns_400() {
        let (app, _repo) = test_app().await;
        let (status, body) = call(&app, get("/api/v1/meal-preps/budget-suggestion")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "INVALID_OWNER");
    }

    #[tokio::test]
    async fn excessive_pagination_returns_400() {
        let (app, _repo) = test_app().await;
        let (status, body) = call(&app, get("/api/v1/meal-preps?limit=1000")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "INVALID_PAGINATION");
    }

    #[tokio::test]
    async fn ingredient_routes_round_trip() {
        let (app, _repo) = test_app().await;
        let (status, body) = call(
            &app,
            post(
                "/api/v1/ingredients",
                json!({"name": "bayam", "category": "vegetable", "unit": "gram"}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let id = body["id"].as_str().unwrap().to_owned();

        let (status, body) = call(
            &app,
            post(
                &format!("/api/v1/ingredients/{id}/prices"),
                json!({"price_per_unit_idr": 2_000}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");

        let (status, body) = call(&app, get("/api/v1/ingredients")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body.as_array().unwrap().len(), 1);

        let (status, _body) = call(&app, get("/api/v1/recipes")).await;
        assert_eq!(status, StatusCode::OK);
    }
}
