# Code Walkthrough

Every roadmap topic and the exact code that demonstrates it. Symbols are named instead of
line numbers so the doc survives edits.

For an exhaustive map of Rust language rules (mutability, ownership, borrowing, lifetimes,
traits, `Send`, `Arc`/`Mutex`, …) to exact files and symbols, see
[`docs/rust-concepts.md`](rust-concepts.md). For the HTTP contract, see
[`docs/api.md`](api.md) and [`docs/openapi.yaml`](openapi.yaml).

## Read the code in this order

1. `crates/config/src/lib.rs` — `AppConfig`, `ConfigError`
2. `crates/domain/src/ids.rs`, `entities.rs`, `ports.rs` — `Idr`, the entities, the traits
3. `services/mealprep/src/generation.rs`, `generation/coordinator.rs` — pure logic + concurrency
4. `services/mealprep/src/service.rs` — the use cases
5. `services/mealprep/src/repositories/sqlx.rs`, `repositories/testing.rs` — the ports, twice
6. `services/mealprep/src/api/` then `main.rs` — HTTP and wiring
7. `labs/rust-fundamentals/src/lessons/` — the beginner topics, in order

## 1. Variables, mutability, shadowing

- `crates/config/src/lib.rs` → `AppConfig::parse`: each setting is read once into an immutable
  struct; defaults come from `unwrap_or_else`.
- `services/mealprep/src/service.rs` → `MealPrepService::submit`: `let mut prep` is mutated, then
  returned by value; `set_budget` shows `Copy` (`Idr`) versus owned (`String`) fields.
- Lab: `labs/rust-fundamentals/src/lessons/01_variables.rs` → `run`.

## 2. Control flow, `match`, expressions

- `services/mealprep/src/service.rs` → `generate`: early returns for the submitted and
  already-generated cases; `submit`: the guard that produces `INCOMPLETE_MENU`.
- `services/mealprep/src/generation.rs` → `propose_menu`: `match` chooses the within-budget arm
  or the fallback, and `if` expressions pick the candidate pool.
- Lab: `02_control_flow.rs` → `run`.

## 3. Structs, enums, methods

- `crates/domain/src/entities.rs` → `MealPrep`, `MealPrepDay`, `MealPrepDetail`,
  `MealPrepStatus::as_str`, `DayStatus`, `Unit`; the `string_enum!` macro generates `Display`
  and `TryFrom<&str>` for each enum.
- `crates/domain/src/ids.rs` → `Idr`: a newtype with `as_i64`, `round_to_thousand`,
  `TryFrom<i64>`, `Add`, `Mul<i32>`, custom `Serialize`/`Deserialize`.
- Lab: `03_structs_enums.rs` → `Shape::area`.

## 4. Ownership

- `services/mealprep/src/main.rs` → builds `Arc<AppConfig>`, `Arc<CacheBackend>`,
  `Arc<SqlxRepositories>` and clones the `Arc`s instead of the data.
- `services/mealprep/src/service.rs` → `generate_menu(prep: MealPrep)` takes the prep by value
  because it updates and stores it; `load_prep` returns an owned `MealPrep`.
- Lab: `04_ownership.rs` → `run` (a move, then the comment showing the old binding is dead).

## 5. Borrowing

- `crates/domain/src/ports.rs` → every method takes `&self` and borrowed inputs
  (`&MealPrep`, `&[MealPrepDay]`, `&str`); nothing is cloned just to satisfy the borrow checker.
- `services/mealprep/src/generation.rs` → `estimate_cost(&[RecipeIngredient], &[IngredientSnapshot])`.
- Lab: `05_borrowing.rs` → `run` (a shared borrow ends before the `&mut` one starts).

## 6. Lifetimes

- `crates/domain/src/ports.rs` → methods returning `impl Future<Output = …> + Send`: the future
  borrows `&self`, so the trait encodes the borrow in its return type.
- `crates/errors/src/lib.rs` → `AppError { code: &'static str, … }`.
- Lab: `06_lifetimes.rs` → `longest<'a>`.

## 7. Error handling

- `crates/errors/src/lib.rs` → `AppError`, `Result<T>`, `IntoResponse` (the JSON envelope).
- `crates/domain/src/ports.rs` → `RepositoryError`, `CacheError` (`thiserror`).
- `services/mealprep/src/generation.rs` → `GenerationError`.
- `services/mealprep/src/service.rs` → `repo_error` maps a port error to a 500; domain
  conflicts become `AppError::conflict` with stable codes.
- Lab: `07_errors.rs` → `parse`.

## 8. Traits and generics

- `crates/domain/src/ports.rs` → `MealPrepRepository`, `IngredientRepository`,
  `RecipeRepository`, `Cache`, `IdempotencyStore`.
- `services/mealprep/src/service.rs` → `MealPrepService<R, C>` with bounds on the ports.
- `services/mealprep/src/api/mod.rs` → `AppRepositories`, `AppCache` (supertrait aliases).
- `services/mealprep/src/generation/coordinator.rs` → `run_once<F, T>` and
  `bounded_map<T, U, F, Fut>`.
- Lab: `08_traits_generics.rs` → `announce<T: Speak>`.

## 9. Iterators and closures

- `services/mealprep/src/generation.rs` → `propose_menu` (`filter_map`, `sort_by`, `iter`).
- `services/mealprep/src/service.rs` → `sum_days` (`map` + `sum`), `suggest_budget`.
- `services/mealprep/src/generation/coordinator.rs` → `bounded_map` takes `F: Fn(T) -> Fut`.
- Lab: `09_iterators_closures.rs` → `run`.

## 10. Modules and crates

- Root `Cargo.toml` → the virtual workspace and `[workspace.dependencies]`.
- `services/mealprep/src/lib.rs` → `api`, `cache`, `generation`, `repositories`, `service`.
- `services/mealprep/src/api/mod.rs` → `dto`, `health`, `ingredients`, `mealpreps`.
- `labs/rust-fundamentals/src/lessons/mod.rs` → `#[path]` keeps ordered file names while the
  modules stay `variables`, `control_flow`, ….
- Lab: `10_modules_crates.rs` → inline `geometry` module.

## 11. Threads

- `labs/rust-fundamentals/src/lessons/11_threads.rs` → `run` (spawn, move, join).
- `services/mealprep/src/main.rs` → Tokio's multi-threaded runtime runs the Axum service;
  `generation/coordinator.rs` spawns scoring tasks on it.

## 12. `Arc` and `Mutex`

- `services/mealprep/src/generation/coordinator.rs` → `Arc<Semaphore>`,
  `Mutex<HashMap<Uuid, Shared>>` with `Arc<dyn Any + Send + Sync>` slots.
- `services/mealprep/src/repositories/testing.rs` → `InMemoryRepositories` and
  `InMemoryCache` expose `Arc<Mutex<…>>` fields and `Arc<AtomicUsize>` counters.
- Lab: `12_arc_mutex.rs` → `run` (8 threads, one counter).

## 13. Async and Tokio

- `services/mealprep/src/main.rs` → `#[tokio::main]`, graceful shutdown, timeout.
- `crates/domain/src/ports.rs` → native async-style traits returning `impl Future + Send`.
- `services/mealprep/src/generation/coordinator.rs` → `bounded_map` with `JoinSet` and an
  owned semaphore permit per task.
- Lab: `13_async_tokio.rs` → `run` (8 overlapping sleeps).

## Testing strategy

- Unit tests live beside the code (`generation.rs`, `service.rs`, `coordinator.rs`,
  `api/mealpreps.rs`, each lab lesson).
- Fakes: `repositories/testing.rs` (`InMemoryRepositories`, `InMemoryCache`, `FailingCache`,
  `CountingCache`) let the service suite run with no infrastructure.
- Integration: `repositories/sqlx.rs` under `#[cfg(feature = "integration")]` with `#[sqlx::test]`.
- Run everything: `cargo test --workspace`; with infrastructure:
  `DATABASE_URL=… cargo test -p mealprep --features integration`.
