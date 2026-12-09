# MealPrep Learning Workspace Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a fully-Rust Cargo workspace with a working meal-prep HTTP service (PostgreSQL + Redis), a runnable Rust-fundamentals lab crate, and the three docs (brainstorming + sequence diagrams, system design, code walkthrough) — including all verification.

**Architecture:** A virtual Cargo workspace: `crates/` holds shared config/errors/telemetry/domain (the shared kernel future services reuse), `services/mealprep` is the Axum service with SQLx repositories and a generic domain service, and `labs/rust-fundamentals` is a separate exercise crate. The service is generic over repository/cache traits so tests use in-memory fakes; DB integration tests are feature-gated. No Go code, no shared DB/migrations with any prior Go project.

**Tech Stack:** Rust stable edition 2024; Tokio 1, Axum 0.8, tower-http 0.6, SQLx 0.8 (runtime queries + `sqlx::migrate!`), PostgreSQL 16, Redis 7 / redis 0.28, Serde 1, UUID 1 (v4), chrono 0.4, tracing 0.1 / tracing-subscriber 0.3, thiserror 2, Clap 4; tests with `sqlx::test`, `tower::ServiceExt`, `http-body-util`.

**Spec:** `docs/superpowers/specs/2026-12-09-mealprep-learning-workspace-design.md`

## Global Constraints

- Fully Rust. No Go source, no Go tooling, no reuse of the Go project's database or migrations.
- Rust stable, edition 2024. Workspace root stays named `rustcode`; all new crates are workspace members with `[workspace.dependencies]` for shared versions.
- Money is integer IDR (`Idr` newtype), never floats. Cost = `quantity × price`; totals rounded to nearest 1,000 IDR.
- Quantities are integers in `piece | gram | ml`; `price_per_unit_idr` is price for one such unit.
- No auth: `owner` is a string supplied at creation. Indonesian menus only; seed via migrations.
- SQLx queries are runtime-checked (`query_as`), never compile-time macros requiring a live DB.
- `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` must pass.
- Default `cargo test --workspace` must pass with **no** database or Redis running; integration tests requiring them are `#[cfg(feature = "integration")]`.
- Status transitions: `draft → menu_generated → submitted`; budget edits never re-run generation; repeat submit = 409; repeat generate returns the existing menu.
- Only `GET /meal-preps/{id}` is cached; cache TTL from config; mutations invalidate `cache:{id}`.

## Review Focus

These are the inputs/conditions the spec implies but no happy-path test proves. Each is pinned by the named test in the owning task:

1. **Submit with fewer than 7 chosen days** must be a 409, not a partial success — `submit_rejects_incomplete_menu` in Task 6 and `full_flow_and_repeat_transitions` in Task 7.
2. **Two concurrent generate calls for one prep** must not insert 14 days — `concurrent_generate_produces_seven_days` in Task 9.
3. **Redis unavailable** must degrade to a DB read, never a 500 — `detail_survives_cache_failure` in Task 8.
4. **Two prices with the same `effective_from`** must resolve deterministically by `(effective_from, id)` — `latest_price_breaks_ties_by_id` in Task 5.
5. **Budget 0 / negative**: negative rejected with 400 `INVALID_BUDGET`; zero allowed but marks all days `over_budget` — `negative_budget_returns_400` and `zero_budget_marks_all_days_over_budget` in Task 7.

---

### Task 1: Workspace scaffolding and `common-config`

**Files:**
- Modify: `Cargo.toml` (root → `[workspace]`), `.gitignore`
- Create: `crates/config/Cargo.toml`, `crates/config/src/lib.rs`

**Interfaces:**
- Consumes: nothing.
- Produces: `common_config::AppConfig` with public fields `database_url: String`, `redis_url: String`, `http_host: String` (default `0.0.0.0`), `http_port: u16` (default `3000`), `log_filter: String` (default `info`), `log_json: bool` (default `false`), `database_max_connections: u32` (default `10`), `generation_max_concurrency: usize` (default `4`), `cache_ttl_secs: u64` (default `300`), `request_timeout_ms: u64` (default `5000`), `shutdown_timeout_secs: u64` (default `10`); `AppConfig::parse<I, K, V>(entries: I) -> Result<Self, ConfigError>` where `I: IntoIterator<Item = (K, V)>, K: AsRef<str>, V: AsRef<str>`; `AppConfig::from_env() -> Result<Self, ConfigError>`; `ConfigError` implements `thiserror::Error` and `Display`. `DATABASE_URL` and `REDIS_URL` are required; malformed numbers error.

- [ ] **Step 1: Write the failing test** in `crates/config/src/lib.rs`:

```rust
#[test]
fn parse_uses_defaults_and_requires_urls() {
    let cfg = AppConfig::parse([
        ("DATABASE_URL", "postgres://u:p@localhost/db"),
        ("REDIS_URL", "redis://localhost:6379"),
    ]).unwrap();
    assert_eq!(cfg.http_port, 3000);
    assert_eq!(cfg.database_max_connections, 10);
    assert_eq!(cfg.generation_max_concurrency, 4);
    assert_eq!(cfg.cache_ttl_secs, 300);
    assert_eq!(cfg.request_timeout_ms, 5000);
    assert_eq!(cfg.shutdown_timeout_secs, 10);
    assert!(AppConfig::parse([("REDIS_URL", "redis://localhost:6379")]).is_err());
    assert!(AppConfig::parse([
        ("DATABASE_URL", "postgres://u:p@localhost/db"),
        ("REDIS_URL", "redis://localhost:6379"),
        ("HTTP_PORT", "not-a-number"),
    ]).is_err());
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test -p common-config`
Expected: FAIL — package `common-config` not found.

- [ ] **Step 3: Implement the manifest and config**

Root `Cargo.toml` becomes a `[workspace]` with `members = ["crates/*", "services/*", "labs/*"]`, `[workspace.dependencies]` holding shared versions, and `[workspace.package] edition = "2024"`. Crate uses `package.name = "common-config"`, `lib.name = "common_config"`. Implement `parse` as pure key/value matching (no global env reads) and `from_env` as `Self::parse(std::env::vars())`. Add `/target` and `.env` to `.gitignore`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p common-config`
Expected: PASS, 1 test.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml .gitignore crates/config
git commit -m "feat: workspace scaffold and config crate"
```

### Task 2: `common-errors` and `common-telemetry`

**Files:**
- Create: `crates/errors/Cargo.toml`, `crates/errors/src/lib.rs`
- Create: `crates/telemetry/Cargo.toml`, `crates/telemetry/src/lib.rs`

**Interfaces:**
- Consumes: `AppConfig.log_filter`, `AppConfig.log_json` from Task 1 (telemetry crate itself takes plain `&str`/`bool`).
- Produces: `common_errors::AppError` (public `status: StatusCode`, `code: &'static str`, `message: String`) with constructors `bad_request(code, msg)`, `not_found(code, msg)`, `conflict(code, msg)`, `internal(msg)`, each taking `impl Into<String>`; implements `Display`, `std::error::Error`, `IntoResponse` (JSON `{"error":{"code":...,"message":...}}`); `common_errors::Result<T>`. `common_telemetry::parse_filter(&str) -> Result<EnvFilter, FilterError>`; `common_telemetry::init_tracing(filter: &str, json: bool)`; `FilterError` implements `Display` + `std::error::Error`.

- [ ] **Step 1: Write failing tests**

In `crates/errors/src/lib.rs`:

```rust
#[test]
fn error_constructors_map_to_status_and_code() {
    let e = AppError::not_found("PREP_NOT_FOUND", "missing");
    assert_eq!(e.status, StatusCode::NOT_FOUND);
    assert_eq!(e.code, "PREP_NOT_FOUND");
    assert_eq!(e.message, "missing");
    assert_eq!(AppError::bad_request("INVALID_BUDGET", "negative").status, StatusCode::BAD_REQUEST);
    assert_eq!(AppError::conflict("ALREADY_SUBMITTED", "done").status, StatusCode::CONFLICT);
    assert_eq!(AppError::internal("boom").status, StatusCode::INTERNAL_SERVER_ERROR);
}
```

In `crates/telemetry/src/lib.rs`:

```rust
#[test]
fn filter_parsing_accepts_valid_and_rejects_invalid() {
    assert!(parse_filter("info,mealprep=debug").is_ok());
    assert!(parse_filter("bogus==").is_err());
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p common-errors -p common-telemetry`
Expected: FAIL — packages not found.

- [ ] **Step 3: Implement both crates**

`errors` depends on axum (workspace dep) for `StatusCode`/`IntoResponse`, uses `serde_json::json!` for the body. `telemetry` depends on `tracing-subscriber` with `env-filter` + `json` features; `init_tracing` installs a global subscriber (call `try_init` and ignore the "already set" error so tests can call it twice), JSON when `json == true`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p common-errors -p common-telemetry`
Expected: PASS, 2 tests total.

- [ ] **Step 5: Commit**

```bash
git add crates/errors crates/telemetry
git commit -m "feat: shared errors and telemetry crates"
```

### Task 3: `mealprep-domain` entities, value objects, ports

**Files:**
- Create: `crates/domain/Cargo.toml`, `crates/domain/src/lib.rs`
- Create: `crates/domain/src/ids.rs`, `entities.rs`, `ports.rs`

**Interfaces:**
- Consumes: nothing new.
- Produces: `mealprep_domain` with:
  - `Idr(i64)`: `TryFrom<i64>` (rejects negative), `as_i64() -> i64`, `round_to_thousand(self) -> Idr`, `Add`, `Mul<i32>`, `Display`, `Serialize`/`Deserialize`.
  - Enums `Unit { Piece, Gram, Ml }`, `IngredientCategory { Vegetable, Protein, Carb, Spice, Other }`, `MealPrepStatus { Draft, MenuGenerated, Submitted }`, `DayStatus { Proposed, Chosen }` — each with `as_str() -> &'static str` matching lowercase SQL values and `Display`.
  - Structs `Ingredient { id: Uuid, name: String, category: IngredientCategory, unit: Unit, available: bool, region: String }`, `IngredientPrice { ingredient_id: Uuid, price: Idr, effective_from: chrono::NaiveDateTime, id: Uuid }`, `Recipe { id: Uuid, name: String, description: String, tags: Vec<String> }`, `RecipeIngredient { recipe_id: Uuid, ingredient_id: Uuid, quantity: i32 }`, `IngredientSnapshot { ingredient_id: Uuid, name: String, unit: Unit, price: Idr }`, `MealPrep { id: Uuid, owner: String, week_start: NaiveDate, budget: Option<Idr>, status: MealPrepStatus, estimated_total: Idr, created_at: NaiveDateTime, submitted_at: Option<NaiveDateTime> }`, `MealPrepDay { id: Uuid, meal_prep_id: Uuid, day_date: NaiveDate, recipe_id: Option<Uuid>, status: DayStatus, estimated_cost: Idr, over_budget: bool }`, `MealPrepDetail { prep: MealPrep, days: Vec<MealPrepDay>, snapshot: Vec<IngredientSnapshot> }`, `MealPrepFilter { owner: Option<String>, from: Option<NaiveDate>, to: Option<NaiveDate>, status: Option<MealPrepStatus>, limit: i64, offset: i64 }` with `Default` (limit 50, offset 0), `BudgetSuggestion { suggested_budget_idr: Option<Idr>, based_on: usize }`.
  - Errors `RepositoryError`, `CacheError` (thiserror).
  - Native async traits (no `async_trait`): `MealPrepRepository { insert, find, insert_snapshot, insert_days, find_days, update_day, update, list, submitted_totals }`, `IngredientRepository { available_snapshot, insert, insert_price, list }`, `RecipeRepository { list, ingredients_for }`, `Cache { get, set, delete }`, `IdempotencyStore { acquire, release }`. Exact method signatures: `async fn find(&self, id: Uuid) -> Result<Option<MealPrep>, RepositoryError>`; `async fn insert_snapshot(&self, prep_id: Uuid, items: &[IngredientSnapshot]) -> Result<(), RepositoryError>`; `async fn insert_days(&self, prep_id: Uuid, days: &[MealPrepDay]) -> Result<(), RepositoryError>`; `async fn find_days(&self, prep_id: Uuid) -> Result<Vec<MealPrepDay>, RepositoryError>`; `async fn list(&self, filter: &MealPrepFilter) -> Result<Vec<MealPrep>, RepositoryError>`; `async fn submitted_totals(&self, owner: &str, limit: i64) -> Result<Vec<Idr>, RepositoryError>`; `async fn available_snapshot(&self, region: &str) -> Result<Vec<IngredientSnapshot>, RepositoryError>`; `async fn ingredients_for(&self, recipe_id: Uuid) -> Result<Vec<RecipeIngredient>, RepositoryError>`; `async fn get(&self, key: &str) -> Result<Option<String>, CacheError>`; `async fn set(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), CacheError>`; `async fn delete(&self, key: &str) -> Result<(), CacheError>`; `async fn acquire(&self, key: &str, ttl_secs: u64) -> Result<bool, CacheError>`; `async fn release(&self, key: &str) -> Result<(), CacheError>`. Other methods follow the same `&self` + borrowed-input pattern and return `Result<(), RepositoryError>` / `Result<Vec<T>, RepositoryError>`.

- [ ] **Step 1: Write failing tests** in `crates/domain/src/lib.rs`:

```rust
#[test]
fn idr_validation_and_rounding() {
    assert!(Idr::try_from(-1).is_err());
    assert_eq!(Idr::try_from(1_234).unwrap().round_to_thousand().as_i64(), 1_000);
    assert_eq!(Idr::try_from(1_500).unwrap().round_to_thousand().as_i64(), 2_000);
    assert_eq!((Idr::try_from(1_000).unwrap() * 3).as_i64(), 3_000);
}

#[test]
fn status_strings_match_sql_values() {
    assert_eq!(MealPrepStatus::Draft.as_str(), "draft");
    assert_eq!(MealPrepStatus::MenuGenerated.as_str(), "menu_generated");
    assert_eq!(MealPrepStatus::Submitted.as_str(), "submitted");
    assert_eq!(DayStatus::Chosen.as_str(), "chosen");
    assert_eq!(Unit::Gram.as_str(), "gram");
    let f = MealPrepFilter::default();
    assert_eq!((f.limit, f.offset), (50, 0));
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p mealprep-domain`
Expected: FAIL — package not found.

- [ ] **Step 3: Implement domain types and ports**

Split into `ids.rs` (Idr), `entities.rs` (enums + structs), `ports.rs` (traits + errors); `lib.rs` re-exports everything. Dependencies: uuid, chrono, serde, thiserror. No sqlx or axum dependency in this crate.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p mealprep-domain`
Expected: PASS, 2 tests.

- [ ] **Step 5: Commit**

```bash
git add crates/domain
git commit -m "feat: domain entities, value objects and ports"
```

### Task 4: Service skeleton, infrastructure files, migrations, health

**Files:**
- Create: `services/mealprep/Cargo.toml`, `services/mealprep/src/main.rs`, `src/api/mod.rs`, `src/api/health.rs`
- Create: `services/mealprep/migrations/001_create_ingredients.sql`, `002_create_prices.sql`, `003_create_recipes.sql`, `004_create_meal_preps.sql`, `005_seed_ingredients.sql`, `006_seed_recipes.sql`
- Create root `docker-compose.yml`, `.env.example`

**Interfaces:**
- Consumes: `AppConfig` (Task 1), `AppError`/`Result` (Task 2), `init_tracing` (Task 2).
- Produces: `mealprep::api::health::live() -> StatusCode` returning 200 with body `"ok"`; `mealprep::api::health::ready(State<PgPool>) -> Result<Json<serde_json::Value>>` returning `{"status":"ready"}` after `SELECT 1`; `mealprep::api::health::health_router(pool: PgPool) -> Router` containing only the two health routes (Task 7 merges it into the full router); binaries `mealprep` and `admin` (admin implemented in Task 5).

- [ ] **Step 1: Write a failing health-route test** in `services/mealprep/src/api/health.rs`:

```rust
#[tokio::test]
async fn live_route_returns_ok() {
    let app = axum::Router::new().route("/health/live", axum::routing::get(live));
    let res = app.oneshot(
        axum::http::Request::builder().uri("/health/live").body(axum::body::Body::empty()).unwrap()
    ).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p mealprep`
Expected: FAIL — package not found.

- [ ] **Step 3: Implement skeleton and infrastructure**

`main.rs`: load `AppConfig::from_env()`, `init_tracing`, build `PgPool` with `max_connections`, `acquire_timeout(5s)`, `idle_timeout(60s)`, `max_lifetime(30m)`, run `sqlx::migrate!("./migrations").run(&pool).await`, bind `http_host:http_port`, serve with `with_graceful_shutdown` on `ctrl_c` plus `tokio::time::timeout(shutdown_timeout_secs, ...)`. Add `tower_http::timeout::TimeoutLayer`, `tower_http::limit::RequestBodyLimitLayer` (1 MB), `tower_http::trace::TraceLayer`, request-id via `tower_http::request_id::SetRequestIdLayer`/`PropagateRequestIdLayer`. `health_router(pool.clone())` is mounted at `/health` here; Task 7's full router merges it.

Migrations (columns use `TEXT` for enums with CHECK constraints, `BIGINT` for IDR, `INTEGER` for quantity, `TIMESTAMPTZ` for timestamps):
- `001`: `ingredients(id UUID PK, name TEXT NOT NULL, category TEXT NOT NULL, unit TEXT NOT NULL, available BOOLEAN NOT NULL, region TEXT NOT NULL)`; `ingredient_prices(id UUID PK, ingredient_id UUID FK, price_per_unit_idr BIGINT NOT NULL, effective_from TIMESTAMPTZ NOT NULL)`.
- `002`: `recipes(id UUID PK, name TEXT NOT NULL, description TEXT NOT NULL, tags TEXT[] NOT NULL DEFAULT '{}')`; `recipe_ingredients(recipe_id UUID FK, ingredient_id UUID FK, quantity INTEGER NOT NULL, PRIMARY KEY (recipe_id, ingredient_id))`.
- `003`: `meal_preps(id UUID PK, owner TEXT NOT NULL, week_start DATE NOT NULL, budget_idr BIGINT NULL, status TEXT NOT NULL, estimated_total_idr BIGINT NOT NULL DEFAULT 0, created_at TIMESTAMPTZ NOT NULL, submitted_at TIMESTAMPTZ NULL)`.
- `004`: `meal_prep_ingredients(meal_prep_id UUID FK, ingredient_id UUID, name_snapshot TEXT, unit_snapshot TEXT, price_snapshot_idr BIGINT, PRIMARY KEY (meal_prep_id, ingredient_id))`; `meal_prep_days(id UUID PK, meal_prep_id UUID FK, day_date DATE NOT NULL, recipe_id UUID NULL FK, status TEXT NOT NULL, estimated_cost_idr BIGINT NOT NULL, over_budget BOOLEAN NOT NULL, chosen_at TIMESTAMPTZ NULL, UNIQUE (meal_prep_id, day_date))`.
- `005`: seed ~20 Indonesian ingredients (bayam, kangkung, cabai, bawang, tomat, ayam, telur, tempe, tahu, ikan, beras, mie, santan, kecap, garam, etc.) with `region = 'id'`, `available = true`, `unit` in `piece|gram|ml`, and one plausible `ingredient_prices` row each.
- `006`: seed ~20 recipes (nasi goreng, ayam rendang, sayur asem, tempe orek, soto ayam, gado-gado, nasi uduk, ikan bakar, tumis kangkung, telur balado, …) with `recipe_ingredients` rows referencing seeded ingredient names via fixed UUIDs defined in `005`.

`docker-compose.yml`: `db` = `postgres:16` with `POSTGRES_USER=mealprep`, `POSTGRES_PASSWORD=mealprep`, `POSTGRES_DB=mealprep`, port 5432, named volume; `redis` = `redis:7-alpine`, port 6379. `.env.example` lists all keys from `AppConfig` with local defaults.

- [ ] **Step 4: Run tests and build to verify**

Run: `cargo test -p mealprep && cargo check -p mealprep`
Expected: PASS, 1 test; `cargo check` clean.

- [ ] **Step 5: Commit**

```bash
git add services/mealprep docker-compose.yml .env.example
git commit -m "feat: service skeleton, migrations and health endpoints"
```

### Task 5: SQLx repositories, in-memory fakes, admin CLI

**Files:**
- Create: `services/mealprep/src/repositories/mod.rs`, `sqlx.rs`, `testing.rs`
- Create: `services/mealprep/src/bin/admin.rs`

**Interfaces:**
- Consumes: domain traits/types (Task 3), `PgPool` from Task 4.
- Produces: `repositories::sqlx::SqlxRepositories::new(pool: PgPool) -> Self` implementing `MealPrepRepository + IngredientRepository + RecipeRepository`; `testing::InMemoryRepositories::default()` implementing the same three traits, with public `Arc<Mutex<...>>` fields for assertion counts; `testing::InMemoryCache` implementing `Cache + IdempotencyStore` with in-memory `HashMap`; `admin` binary with Clap subcommands `seed-ingredients` and `add-price --name <NAME> --price-idr <IDR> --effective-from <RFC3339>` writing through `SqlxRepositories`.

- [ ] **Step 1: Write the failing integration test** in `services/mealprep/src/repositories/sqlx.rs`:

```rust
#[cfg(feature = "integration")]
#[sqlx::test]
async fn latest_price_breaks_ties_by_id(pool: PgPool) {
    let repo = SqlxRepositories::new(pool);
    let ing = Ingredient { id: Uuid::new_v4(), name: "bayam".into(), category: IngredientCategory::Vegetable,
        unit: Unit::Gram, available: true, region: "id".into() };
    repo.insert(&ing).await.unwrap();
    let ts = Utc::now().naive_utc();
    repo.insert_price(&IngredientPrice { id: Uuid::from_u128(1), ingredient_id: ing.id,
        price: Idr::try_from(20).unwrap(), effective_from: ts }).await.unwrap();
    repo.insert_price(&IngredientPrice { id: Uuid::from_u128(2), ingredient_id: ing.id,
        price: Idr::try_from(25).unwrap(), effective_from: ts }).await.unwrap();
    let snap = repo.available_snapshot("id").await.unwrap();
    assert_eq!(snap.iter().find(|s| s.ingredient_id == ing.id).unwrap().price.as_i64(), 25);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `DATABASE_URL=postgres://mealprep:mealprep@localhost:5432/mealprep cargo test -p mealprep --features integration`
Expected: FAIL — `SqlxRepositories` not found (start compose with `docker compose up -d db` first).

- [ ] **Step 3: Implement repositories and fakes**

`SqlxRepositories` uses runtime `sqlx::query_as::<_, T>` and `query`, mapping snake_case columns to domain structs (`FromRow` only in the repository layer). Current price = `ORDER BY effective_from DESC, id DESC LIMIT 1`. `available_snapshot` joins the latest price for `available = true` and `region`. `submitted_totals` orders by `submitted_at DESC LIMIT $1`. In-memory fakes store `Mutex<HashMap<Uuid, ...>>` and expose counters as `Arc<AtomicUsize>`. Admin CLI uses Clap `Parser`/`Subcommand` and the same repository methods.

- [ ] **Step 4: Run tests to verify they pass**

Run: `DATABASE_URL=postgres://mealprep:mealprep@localhost:5432/mealprep cargo test -p mealprep --features integration && cargo check -p mealprep --bins`
Expected: PASS, integration test passes; both binaries compile.

- [ ] **Step 5: Commit**

```bash
git add services/mealprep/src/repositories services/mealprep/src/bin
git commit -m "feat: sqlx repositories, fakes and admin CLI"
```

### Task 6: Domain service — initiation, generation, choices, submit, budget, queries

**Files:**
- Create: `services/mealprep/src/service.rs`, `src/generation.rs`
- Modify: `services/mealprep/src/lib.rs` (module declarations)

**Interfaces:**
- Consumes: domain types/traits (Task 3), `AppError` (Task 2), `AppConfig` (Task 1), fakes (Task 5).
- Produces: `generation::estimate_cost(requirements: &[RecipeIngredient], snapshot: &[IngredientSnapshot]) -> Option<Idr>`; `generation::propose_menu(recipes: &[Recipe], requirements: &HashMap<Uuid, Vec<RecipeIngredient>>, snapshot: &[IngredientSnapshot], days: &[NaiveDate], budget: Option<Idr>) -> Result<Vec<MealPrepDay>, GenerationError>` (one day per `days` entry, seven consecutive days from `week_start`; skip recipes needing unavailable ingredients; avoid repeats; prefer cost ≤ `budget/7`; cheapest-first with name tie-break; if feasible recipes exist but none within budget choose cheapest and set `over_budget = true`; if no feasible recipe at all, `Err(GenerationError::NoFeasibleRecipe)`); `MealPrepService<R, C>::new(repo: Arc<R>, cache: Arc<C>, config: Arc<AppConfig>) -> Self`; methods `initiate(input: InitiateInput) -> Result<MealPrep>`, `generate(prep_id: Uuid) -> Result<Vec<MealPrepDay>>`, `choose(prep_id: Uuid, date: NaiveDate, recipe_id: Uuid) -> Result<MealPrepDay>`, `submit(prep_id: Uuid) -> Result<MealPrep>`, `set_budget(prep_id: Uuid, budget: Idr) -> Result<MealPrep>`, `detail(prep_id: Uuid) -> Result<MealPrepDetail>`, `list(filter: MealPrepFilter) -> Result<Vec<MealPrep>>`, `suggest_budget(owner: &str) -> Result<BudgetSuggestion>`. `InitiateInput { owner: String, week_start: NaiveDate, budget: Option<Idr>, region: String }`. `GenerationError` implements `std::error::Error`. Generation and submit use `AppError::conflict("ALREADY_SUBMITTED"/"MENU_EXISTS", ...)` for invalid transitions; generate with existing days returns them (no error).

- [ ] **Step 1: Write failing tests** in `services/mealprep/src/service.rs` (`#[cfg(test)] mod tests`) and `generation.rs`:

```rust
#[test]
fn propose_menu_respects_availability_and_budget() {
    // two recipes: "nasi goreng" needs 1 available ingredient at 1000; "ayam bakar" needs an unavailable ingredient;
    // budget 7000 over 7 days -> daily 1000. Assert: 7 days, all recipe_id = nasi goreng's id,
    // over_budget = false, day_date = week_start + i days for a non-Monday week_start (e.g. 2026-12-10).
}

#[test]
fn estimate_cost_returns_none_for_missing_ingredient() {
    let req = [RecipeIngredient { recipe_id: Uuid::nil(), ingredient_id: Uuid::new_v4(), quantity: 2 }];
    assert!(estimate_cost(&req, &[]).is_none());
}

#[tokio::test]
async fn submit_rejects_incomplete_menu() {
    // fake repo with 6 chosen + 1 proposed day; service.submit(id) must return
    // AppError { status: CONFLICT, code: "INCOMPLETE_MENU" }.
}

#[tokio::test]
async fn price_change_after_initiation_does_not_change_estimate() {
    // initiate, then mutate fake repo price; generate must use snapshot price, not new price.
}

#[tokio::test]
async fn set_budget_after_submit_keeps_status_and_recomputes() {
    // submit, set_budget(lower), assert status == Submitted and days' over_budget recalculated.
}

#[tokio::test]
async fn suggest_budget_averages_last_five_and_rounds() {
    // fake submitted_totals returns [1000, 2000, 3000] -> suggested 2000, based_on 3;
    // empty -> suggested_budget_idr None, based_on 0.
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p mealprep --lib`
Expected: FAIL — `service`/`generation` modules not found.

- [ ] **Step 3: Implement pure generation and the generic service**

Implement `estimate_cost` (sum `quantity × price`, `None` if any ingredient missing from snapshot), `propose_menu` (deterministic, sorted by name; `Idr::round_to_thousand` on costs), then `MealPrepService` with `where R: MealPrepRepository + IngredientRepository + RecipeRepository, C: Cache + IdempotencyStore`. On `initiate`, fetch `available_snapshot`, insert prep + snapshot. On `generate`, if `find_days` returns 7, return them unchanged; otherwise score candidates and `insert_days`, set status `menu_generated`. On `submit`, require all 7 days `Chosen`, set status/total. `suggest_budget`: average `submitted_totals(owner, 5)`, round to 1,000.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p mealprep --lib`
Expected: PASS, all new tests.

- [ ] **Step 5: Commit**

```bash
git add services/mealprep/src/service.rs services/mealprep/src/generation.rs services/mealprep/src/lib.rs
git commit -m "feat: meal-prep domain service and generation logic"
```

### Task 7: HTTP API routes

**Files:**
- Create: `services/mealprep/src/api/dto.rs`, `src/api/mealpreps.rs`, `src/api/ingredients.rs`
- Modify: `services/mealprep/src/api/mod.rs`

**Interfaces:**
- Consumes: `MealPrepService` (Task 6), `AppError` (Task 2), domain DTOs.
- Produces: `AppState<R, C> { pub service: Arc<MealPrepService<R, C>>, pub pool: PgPool }` with a `new` constructor; `api::router<R, C>(state: AppState<R, C>) -> Router` registering routes from the spec table; DTOs with `Deserialize`/`Serialize`: `CreateMealPrepRequest { owner: String, week_start: NaiveDate, budget_idr: Option<i64>, region: Option<String> }`, `ChooseRequest { recipe_id: Uuid }`, `BudgetRequest { budget_idr: i64 }`, `CreateIngredientRequest`, `AddPriceRequest`, `BudgetSuggestionResponse`.

- [ ] **Step 1: Write failing handler tests** in `src/api/mealpreps.rs`:

```rust
#[tokio::test]
async fn negative_budget_returns_400() {
    // POST /api/v1/meal-preps with budget_idr: -1 -> 400 and body error.code == "INVALID_BUDGET"
}

#[tokio::test]
async fn full_flow_and_repeat_transitions() {
    // initiate -> generate -> 7x choose -> submit; assert 200 each.
    // repeat generate returns the same 7 day ids; repeat submit -> 409 "ALREADY_SUBMITTED".
    // incomplete submit (separate prep) -> 409 "INCOMPLETE_MENU".
}

#[tokio::test]
async fn zero_budget_marks_all_days_over_budget() {
    // create with budget_idr: 0, generate; all 7 days have over_budget == true, status 200.
}

#[tokio::test]
async fn missing_prep_returns_404() {
    // GET /api/v1/meal-preps/<random uuid> -> 404 "PREP_NOT_FOUND"
}

#[tokio::test]
async fn budget_suggestion_without_history_is_null() {
    // GET /api/v1/meal-preps/budget-suggestion?owner=nobody -> 200, suggested_budget_idr null, based_on 0
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p mealprep --lib`
Expected: FAIL — route modules not found.

- [ ] **Step 3: Implement DTOs and handlers**

Use axum extractors (`State`, `Json`, `Path`, `Query`), validate `budget_idr >= 0` in `CreateMealPrepRequest::into_input` and `BudgetRequest`, rejecting negative with `AppError::bad_request("INVALID_BUDGET", ...)`. Define `AppState<R, C> { service: Arc<MealPrepService<R, C>>, pool: PgPool }` here and build the full `router<R, C>(state: AppState<R, C>)` by merging Task 4's `health_router(pool.clone())` with the API router. Wire every route from the spec table, including `GET /api/v1/ingredients`, `POST /api/v1/ingredients`, `POST /api/v1/ingredients/{id}/prices`, `GET /api/v1/recipes`, and `GET /meal-preps/{id}` (detail, cache handled in Task 8). Register `/api/v1/meal-preps/budget-suggestion` **before** `/api/v1/meal-preps/{id}` so the literal path wins.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p mealprep --lib`
Expected: PASS, all handler tests.

- [ ] **Step 5: Commit**

```bash
git add services/mealprep/src/api
git commit -m "feat: HTTP API for meal-prep flow"
```

### Task 8: Redis cache, idempotency, graceful degradation

**Files:**
- Create: `services/mealprep/src/cache/mod.rs`, `src/cache/redis.rs`
- Modify: `services/mealprep/src/testing.rs`, `src/service.rs`, `src/main.rs`

**Interfaces:**
- Consumes: domain `Cache`/`IdempotencyStore`, `AppConfig.cache_ttl_secs`.
- Produces: `cache::redis::RedisCache::new(url: &str) -> Result<Self, CacheError>` with `redis::aio::ConnectionManager`; implements both traits; on any Redis error `get` returns `Ok(None)` and `set`/`delete`/`release` log a warning and return `Ok(())`, `acquire` logs and returns `Ok(true)` (fail open). `testing::FailingCache` implements both traits returning `Err(CacheError::Unavailable)` for every method. `testing::CountingCache` wraps `InMemoryCache` with `Arc<AtomicUsize>` get/set/delete counters.

- [ ] **Step 1: Write failing tests** in `src/service.rs` tests module:

```rust
#[tokio::test]
async fn detail_uses_cache_then_invalidates_on_mutation() {
    // CountingCache: call detail twice -> repo find called once; set_budget -> cache.delete called once.
}

#[tokio::test]
async fn detail_survives_cache_failure() {
    // FailingCache: detail returns Ok with fresh DB data; no 500.
}

#[tokio::test]
async fn idempotency_lease_blocks_duplicate_generate() {
    // fake IdempotencyStore.acquire returns false -> generate returns existing menu without re-scoring.
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p mealprep --lib`
Expected: FAIL — `FailingCache`/`CountingCache` not found.

- [ ] **Step 3: Implement Redis cache and wire it**

`RedisCache` uses `redis::cmd("GET"/"SET ... EX"/"DEL"/"SET key val NX EX ttl")` via `ConnectionManager`. In `service.rs`, `detail` checks `cache.get("cache:{id}")`, falls back to repo + `cache.set(..., ttl)`, returns parsed JSON; `initiate`/`generate`/`choose`/`submit`/`set_budget` call `cache.delete("cache:{id}")`; `generate` checks `idempotency.acquire("generation:{id}", ttl)` before scoring and `release` after. `main.rs` constructs `RedisCache` and passes it as `Arc<C>` into `MealPrepService`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p mealprep --lib && cargo check -p mealprep`
Expected: PASS, all tests.

- [ ] **Step 5: Commit**

```bash
git add services/mealprep/src/cache services/mealprep/src/service.rs services/mealprep/src/testing.rs services/mealprep/src/main.rs
git commit -m "feat: redis cache, idempotency and graceful degradation"
```

### Task 9: Bounded generation concurrency and duplicate coalescing

**Files:**
- Create: `services/mealprep/src/generation/coordinator.rs`
- Modify: `services/mealprep/src/generation.rs`, `src/service.rs`

**Interfaces:**
- Consumes: `AppConfig.generation_max_concurrency`, `tokio::sync::{Semaphore, Mutex}`.
- Produces: `generation::coordinator::GenerationCoordinator { pub async fn run_once<F, T>(&self, id: Uuid, f: F) -> T where F: Future<Output = T> }` — concurrent callers with the same id share one future's result by storing a `JoinHandle` in `Arc<Mutex<HashMap<Uuid, JoinHandle<T>>>>` (use `Arc<Mutex<HashSet<Uuid>>>` + a `watch`/`Notify` channel if `JoinHandle` sharing is awkward; either is acceptable as long as only one generation runs). `MealPrepService::generate` uses `JoinSet` + the semaphore to score the seven days concurrently, with `Arc<Vec<IngredientSnapshot>>` shared between tasks; the coordinator wraps the whole generate call.

- [ ] **Step 1: Write failing tests** in `src/generation/coordinator.rs`:

```rust
#[tokio::test]
async fn concurrent_generate_produces_seven_days() {
    // two concurrent service.generate(id) calls with empty fake days;
    // assert fake insert_days called once and find_days returns exactly 7 rows.
}

#[tokio::test]
async fn coordinator_runs_future_once_for_same_id() {
    // Arc<AtomicUsize> counter; tokio::join!(coordinator.run_once(id, f), coordinator.run_once(id, f));
    // assert counter == 1 and both callers got the same value.
}

#[tokio::test]
async fn generation_respects_concurrency_limit() {
    // max concurrency 2; 7 scoring tasks that increment/decrement AtomicUsize with a small sleep;
    // assert observed max <= 2.
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p mealprep --lib`
Expected: FAIL — coordinator module not found.

- [ ] **Step 3: Implement coordinator and concurrent scoring**

`GenerationCoordinator::run_once` removes the id from the in-flight map when done so later calls can run again; construct the coordinator inside `MealPrepService::new` (no signature change). `MealPrepService::generate` acquires a semaphore permit per day, spawns scoring into `JoinSet`, collects results in day order, and stores days via `insert_days`. The DB guard (`find_days` returns 7 → return unchanged) remains the permanent idempotency check, so behaviour is correct even after coordinator state is lost or Redis TTL expires.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p mealprep --lib`
Expected: PASS, all tests.

- [ ] **Step 5: Commit**

```bash
git add services/mealprep/src/generation services/mealprep/src/service.rs
git commit -m "feat: bounded concurrent generation and coalescing"
```

### Task 10: `rust-fundamentals` lab crate

**Files:**
- Create: `labs/rust-fundamentals/Cargo.toml`, `src/main.rs`, `src/lib.rs`
- Create: `labs/rust-fundamentals/src/lessons/01_variables.rs` … `13_async_tokio.rs` (13 files)
- Create: `labs/rust-fundamentals/README.md`

**Interfaces:**
- Consumes: Clap 4, Tokio 1. No service dependency.
- Produces: `rust_fundamentals::lessons::<module>::run()` for each of: `variables`, `control_flow`, `structs_enums`, `ownership`, `borrowing`, `lifetimes`, `errors`, `traits_generics`, `iterators_closures`, `modules_crates`, `threads`, `arc_mutex`, `async_tokio`. Binary `rust-fundamentals` with Clap `Cli { lesson: Option<String> }`; no argument lists all lessons and exits 0; an unknown lesson exits non-zero with a clear message.

- [ ] **Step 1: Write failing tests for the lessons** — one `#[test]` per lesson with assertions on its `run()` outputs (e.g. `variables::run()` returns a tuple checked by the test; `ownership::run()` demonstrates a move and asserts the original is no longer usable via a returned flag; `arc_mutex::run()` spawns 8 threads incrementing a shared counter and asserts 8; `async_tokio::run()` uses `#[tokio::test]` and asserts concurrent sleeps finish in ~1 tick, not 8). Give each test a descriptive name like `ownership_move_is_explicit`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p rust-fundamentals`
Expected: FAIL — package not found.

- [ ] **Step 3: Implement the lab crate**

Each lesson module: a 1–3 line `//!` comment naming the roadmap topic and the service counterpart (from the spec's "where the Rust topics land"), a `pub fn run()` returning a simple value the test asserts, and its `#[cfg(test)]` module. Keep lessons short and independent. `README.md` is a table: video topic → lesson module → service file that demonstrates it.

- [ ] **Step 4: Run tests and CLI to verify**

Run: `cargo test -p rust-fundamentals && cargo run -q -p rust-fundamentals -- ownership`
Expected: PASS, 13 tests; CLI prints the ownership lesson output and exits 0.

- [ ] **Step 5: Commit**

```bash
git add labs/rust-fundamentals
git commit -m "feat: rust fundamentals lab crate"
```

### Task 11: Documentation — brainstorming, system design, code walkthrough

**Files:**
- Create: `docs/brainstorming.md`, `docs/system-design.md`, `docs/code-walkthrough.md`
- Modify: `docs/superpowers/specs/2026-12-09-mealprep-learning-workspace-design.md` (status → approved)

**Interfaces:**
- Consumes: all code from Tasks 1–10, the spec, the video transcript summary in the spec.
- Produces: three docs with exact content:
  - `brainstorming.md`: the questions/decisions from this conversation (Rust not Go, Go is prior art with separate DB/migrations, two-part workspace, one service now, builder-check resolutions, budget suggestion in v1, five future related services), plus Mermaid `sequenceDiagram` copied from the spec and a `flowchart LR` showing workspace crates/services.
  - `system-design.md`: resource table (DB pool limits, generation semaphore, cache TTL, timeouts, request-id/tracing, graceful shutdown, health, migrations, tests), failure modes, and a "how to add the next service" section with the five candidate services from the spec.
  - `code-walkthrough.md`: one section per roadmap topic with the exact file path and symbol names (use `codegraph_codegraph_explore` or grep to find current symbols; reference by path + symbol, not line numbers) explaining what the code does and which Rust concept it demonstrates, plus a short "read the code in this order" list.

- [ ] **Step 1: Verify docs are missing**

Run: `for f in docs/brainstorming.md docs/system-design.md docs/code-walkthrough.md; do test -f "$f" && echo "EXISTS $f" || echo "MISSING $f"; done`
Expected: three `MISSING` lines.

- [ ] **Step 2: Write the three docs**

Fill in the exact content above. Include at least one ` ```mermaid ` block in `brainstorming.md` and one in `system-design.md`. Change the spec status line to `Status: approved`.

- [ ] **Step 3: Verify docs**

Run: `wc -l docs/brainstorming.md docs/system-design.md docs/code-walkthrough.md && grep -c '```mermaid' docs/brainstorming.md docs/system-design.md`
Expected: each doc ≥ 40 lines; mermaid count ≥ 1 per doc.

- [ ] **Step 4: Commit**

```bash
git add docs
git commit -m "docs: brainstorming, system design and code walkthrough"
```

### Task 12: Full verification and smoke test

**Files:** none (verification only). Fix any failures in the task that owns the code.

**Interfaces:**
- Consumes: everything from Tasks 1–11; `docker-compose.yml` from Task 4; `.env.example`.

- [ ] **Step 1: Format check**

Run: `cargo fmt --all -- --check`
Expected: exit 0, no diffs.

- [ ] **Step 2: Lint**

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: exit 0, no warnings.

- [ ] **Step 3: Default tests (no infrastructure)**

Run: `cargo test --workspace`
Expected: PASS with no DB/Redis running.

- [ ] **Step 4: Integration tests**

Run: `docker compose up -d db redis` then `DATABASE_URL=postgres://mealprep:mealprep@localhost:5432/mealprep cargo test -p mealprep --features integration`
Expected: PASS.

- [ ] **Step 5: Release build**

Run: `cargo build --release --workspace`
Expected: exit 0.

- [ ] **Step 6: Manual end-to-end smoke**

Run: `cp .env.example .env && cargo run -p mealprep` in one shell, then:
```bash
curl -s localhost:3000/health/live
PREP=$(curl -s -X POST localhost:3000/api/v1/meal-preps -H 'content-type: application/json' -d '{"owner":"smoke","week_start":"2026-12-10","budget_idr":70000}')
ID=$(echo "$PREP" | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
curl -s -X POST "localhost:3000/api/v1/meal-preps/$ID/menu/generate" | python3 -m json.tool
curl -s "localhost:3000/api/v1/meal-preps/$ID" | python3 -m json.tool
```
Expected: live returns `ok`; generate returns exactly 7 days; detail returns the prep with 7 days. Shut the service down with Ctrl-C; confirm a clean shutdown log.

- [ ] **Step 7: Commit any fixes**

```bash
git add -A && git commit -m "fix: verification findings"
```
Run only if earlier steps required fixes; otherwise skip.
