# Rust Rules in This Project — a Code Map

This document answers *"where is mutability, ownership, borrowing, etc. in this
codebase?"* with exact file paths and symbol names. It complements
`docs/code-walkthrough.md` (the roadmap-topic tour) and `docs/system-design.md`
(the operational design). Every symbol below exists in the tree; grep the path
and symbol name to see it.

Legend: **CR** = `crates/`, **SVC** = `services/mealprep/`, **LAB** = `labs/rust-fundamentals/`.

---

## 1. Variables, mutability, shadowing

| Concept | Where | What happens |
|---|---|---|
| Immutable binding by default | CR `config/src/lib.rs` → `AppConfig::parse` | `let map: HashMap<…> = …` is never changed; settings become an immutable struct. |
| `mut` opt-in | CR `domain/src/ids.rs` → `Idr::round_to_thousand` | A value is returned, not mutated; contrast CR `domain/src/ports.rs` → `InMemoryRepositories::update_day`, which mutates a `Mutex` guard. |
| Shadowing | LAB `lessons/01_variables.rs` → `run` | `let base = base + 10;` rebinds `base`; the original `i32` is `Copy`, so no move occurs. |
| Interior mutability (`Cell`-style via `Mutex`) | SVC `repositories/testing.rs` → `InMemoryRepositories` fields; SVC `generation/coordinator.rs` → `in_flight: Mutex<…>` | The struct field itself is not `mut`, but its contents change behind a lock. |
| `static` data | SVC `repositories/sqlx.rs` → `PREP_COLUMNS: &str` | A shared `&'static str` for the repeated column list. |
| Constants | CR `domain/src/ids.rs` → `Idr::ZERO`; LAB `lessons/mod.rs` → `ALL` | `const` items, no allocation. |

## 2. Ownership

| Concept | Where | What happens |
|---|---|---|
| Owned values passed by value | CR `domain/src/entities.rs` → `Ingredient.name: String`, `MealPrep.owner: String` | Each entity owns its strings. |
| Moving into a struct | CR `domain/src/entities.rs` → structs; SVC `service.rs` → `InitiateInput` | `InitiateInput { owner: input.owner, … }` moves the `String` out of `input`; `input` cannot be used afterwards. |
| Taking by value to update | SVC `service.rs` → `generate_menu(prep: MealPrep)` | The prep is consumed and returned in modified form (`mut prep`) before persistence. |
| Returning owned data | SVC `service.rs` → `load_prep` | A cloned `MealPrep` comes back from the repository; the caller owns it. |
| Shared ownership (`Arc<T>`) | SVC `main.rs` → `Arc<AppConfig>`, `Arc<CacheBackend>`, `Arc<SqlxRepositories>`, `Arc<MealPrepService<…>>`; SVC `api/mod.rs` → `AppState.service: Arc<…>` | Many handlers share one service; no deep copies. |
| Clone-on-lease | SVC `generation/coordinator.rs` → `Arc<Semaphore>` and `acquire_owned()` | A permit owns a semaphore reference so it can be sent into a spawned task. |
| Explicit move into thread/task | LAB `lessons/11_threads.rs` → `spawn(move || i * 2)`; SVC `service.rs` → `bounded_map` closure `move |recipe|` | Captures transfer ownership into the new execution context. |
| `Copy` vs `Clone` | CR `domain/src/ids.rs` → `Idr` derives `Copy` (one `i64`); CR `domain/src/entities.rs` → `MealPrep` derives `Clone` (strings) | Cheap bitwise copy vs explicit deep clone. |
| `Drop` (implicit) | SVC `generation/coordinator.rs` → `_permit` guard in `bounded_map` | The semaphore permit is returned when the guard is dropped at task end. |

## 3. Borrowing

| Concept | Where | What happens |
|---|---|---|
| `&self` receivers | CR `domain/src/ports.rs` → **all** port methods | Repositories and caches are shared, not consumed. |
| Borrowed slices | CR `domain/src/ports.rs` → `insert_snapshot(…, &[IngredientSnapshot])`, `insert_days(…, &[MealPrepDay])` | No allocation just to pass a list. |
| Borrowed scalar | CR `domain/src/ports.rs` → `Cache::get(&self, key: &str)` | A key is read, not owned. |
| Mutable borrow | SVC `service.rs` → `choose`: `let mut days`, `days.iter_mut().find(…)`, `day.recipe_id = …`; `set_budget`: `for day in &mut days` | Exactly one exclusive borrow at a time; the shared borrow ends before mutation. |
| Mutex guard as borrow | SVC `repositories/testing.rs` → `self.preps.lock().unwrap()` then `.get_mut(&id)` | Exclusive access is enforced at runtime by the lock. |
| LAB demonstration | LAB `lessons/05_borrowing.rs` → `run` | A shared `text.len()` borrow ends before `text.push_str(…)`. |

## 4. Lifetimes and references with `impl Trait`

| Concept | Where | What happens |
|---|---|---|
| Elided lifetimes | CR `domain/src/ports.rs` → `fn find(&self, id: Uuid) -> impl Future<Output = …> + Send` | The returned future borrows `&self`; elision ties it to the receiver. |
| Explicit lifetime | LAB `lessons/06_lifetimes.rs` → `longest<'a>(a: &'a str, b: &'a str) -> &'a str` | The output cannot outlive either input. |
| `'static` references | CR `errors/src/lib.rs` → `AppError.code: &'static str`; SVC `repositories/sqlx.rs` → `PREP_COLUMNS` | Constant strings live for the whole program. |
| `'static` bounds for spawned work | SVC `service.rs` → `R: … + 'static`, `C: … + 'static`; SVC `generation/coordinator.rs` → `F: Future + Send`, `T: Clone + Send + Sync + 'static` | Tokio tasks must own their captures. |
| Borrowed future parameters | SVC `generation/coordinator.rs` → `bounded_map` closure `Fn(T) -> Fut` | Each task owns its item `T`; no borrow crosses the spawn boundary. |

## 5. Structs, enums, pattern matching

| Concept | Where | What happens |
|---|---|---|
| Struct with named fields | CR `domain/src/entities.rs` → `MealPrep`, `MealPrepDay`, `MealPrepDetail`, `IngredientSnapshot` | Data-only domain records. |
| Newtype pattern | CR `domain/src/ids.rs` → `Idr(i64)` | A private inner value enforces non-negativity at the type boundary. |
| Fieldless enums | CR `domain/src/entities.rs` → `Unit`, `IngredientCategory`, `MealPrepStatus`, `DayStatus` | SQL text states as variants. |
| Data-carrying enum | SVC `cache/mod.rs` → `CacheBackend::{Redis, Noop}`; LAB `lessons/03_structs_enums.rs` → `Shape::Circle(f64)` | Runtime choice with typed payloads. |
| Exhaustive `match` | LAB `lessons/02_control_flow.rs` → `run`; SVC `service.rs` → `map_err(|e| match e { GenerationError::NoFeasibleRecipe => … })` | Adding a variant forces a compile error until handled. |
| Guarded match arm | LAB `lessons/02_control_flow.rs` → `n if n % 2 == 0` | Pattern guard. |
| `if let` / `let … else` | SVC `generation/coordinator.rs` → `if let Some(existing) = …`; SVC `service.rs` → `if let Ok(raw) = serde_json::to_string(…)` | Concise handling of one variant. |
| `Option` chaining | CR `config/src/lib.rs` → `map(…).unwrap_or_else(…)`; SVC `repositories/sqlx.rs` → `row.map(MealPrep::try_from).transpose()` | `Option`/`Result` combinators instead of branching. |
| `?` operator | SVC `service.rs` → nearly every use case | Early return of errors. |
| Derives (`Debug`, `Clone`, `PartialEq`, `Eq`, `Serialize`, `Deserialize`, `Default`) | CR `domain/src/entities.rs`, `config/src/lib.rs`; SVC `api/dto.rs` | Compiler-generated traits; `MealPrepFilter::default()` supplies `limit: 50, offset: 0`. |
| Methods and associated functions | CR `domain/src/ids.rs` → `Idr::as_i64`, `round_to_thousand`, `checked_add`; LAB `lessons/03_structs_enums.rs` → `Point::origin`, `Shape::area` | `&self` vs no receiver. |

## 6. Error handling

| Concept | Where | What happens |
|---|---|---|
| Custom error enum with `thiserror` | CR `errors/src/lib.rs` → `AppError`; CR `domain/src/ports.rs` → `RepositoryError`, `CacheError`; CR `config/src/lib.rs` → `ConfigError`; CR `domain/src/ids.rs` → `InvalidIdr`; SVC `generation.rs` → `GenerationError` | `#[error("…")]` provides `Display`; `thiserror` implements `std::error::Error`. |
| Manual `Display` + `Error` | CR `errors/src/lib.rs` → `impl std::fmt::Display for AppError`, `impl std::error::Error for AppError` | The error carries status, code, message. |
| Result alias | CR `errors/src/lib.rs` → `pub type Result<T> = std::result::Result<T, AppError>` | One alias used by all handlers and service methods. |
| Error-to-HTTP conversion | CR `errors/src/lib.rs` → `impl IntoResponse for AppError` | JSON `{"error":{"code":…,"message":…}}` with the right status. |
| Error mapping across layers | SVC `service.rs` → `repo_error(RepositoryError) -> AppError`; SVC `repositories/sqlx.rs` → `db_err(sqlx::Error)`, `bad_value` | Driver errors never reach handlers as raw types. |
| Graceful degradation instead of errors | SVC `cache/redis.rs` → `get` returns `Ok(None)` on Redis errors; `set`/`delete`/`release` log and return `Ok(())`; `acquire` fails open | A cache outage is not a request failure. |
| Typed fallible conversion | CR `domain/src/ids.rs` → `TryFrom<i64> for Idr`; CR `domain/src/entities.rs` → `TryFrom<&str>` for enums; SVC `api/dto.rs` → `into_input`, `into_idr`, `into_filter`, `into_owner` | Bad values become 400s rather than panics. |
| Checked arithmetic | CR `domain/src/ids.rs` → `checked_add`, `checked_mul`; SVC `generation.rs` → `estimate_cost`; SVC `service.rs` → `sum_days` | Overflow returns `None`/500 instead of wrapping. |
| Panic-free fallback | SVC `service.rs` → `sum_days` uses `try_fold` | No `unwrap()` on user data. |

## 7. Traits, generics, trait bounds

| Concept | Where | What happens |
|---|---|---|
| Trait definition | CR `domain/src/ports.rs` → `MealPrepRepository`, `IngredientRepository`, `RecipeRepository`, `Cache`, `IdempotencyStore` | Ports the service depends on. |
| Native async in traits | CR `domain/src/ports.rs` → `fn …(&self) -> impl Future<Output = …> + Send` (no `async_trait`) | Each implementation still uses `async fn`/`async` blocks. |
| Generic struct | SVC `service.rs` → `MealPrepService<R, C>` | `R: MealPrepRepository + IngredientRepository + RecipeRepository`, `C: Cache + IdempotencyStore`. |
| Supertrait alias | SVC `api/mod.rs` → `AppRepositories`, `AppCache` | One bound for handlers instead of a long `where` clause. |
| Generic functions | SVC `generation/coordinator.rs` → `run_once<F, T>`, `bounded_map<T, U, F, Fut>`; LAB `lessons/08_traits_generics.rs` → `announce<T: Speak>` | Behavior is parameterized, not hard-coded. |
| Multiple implementations of one trait | SVC `repositories/sqlx.rs` → `SqlxRepositories`; SVC `repositories/testing.rs` → `InMemoryRepositories`, `InMemoryCache`, `FailingCache`, `CountingCache`; SVC `cache/mod.rs` → `CacheBackend`, `NoopCache` | Production and test swap without touching the service. |
| Trait implementation with custom logic | SVC `repositories/testing.rs` → `CountingCache` wraps `InMemoryCache` and increments `Arc<AtomicUsize>` counters | Composition instead of duplication. |
| `From` conversion | SVC `api/dto.rs` → `impl From<BudgetSuggestion> for BudgetSuggestionResponse` | Domain → API shape. |
| `TryFrom` with error | CR `domain/src/ids.rs`, `domain/src/entities.rs` | Type-safe parsing. |
| Trait objects (type erasure) | SVC `generation/coordinator.rs` → `Arc<dyn Any + Send + Sync>` | One in-flight map serves several result types. |

## 8. Iterators, closures, `Iterator` adaptors

| Concept | Where | What happens |
|---|---|---|
| `filter_map` / `sort_by` / `iter().find` | SVC `generation.rs` → `propose_menu` | Candidate scoring without mutable index loops. |
| `map` + `sum` / `try_fold` | SVC `service.rs` → `sum_days`, `suggest_budget` | Totals and averages. |
| `collect::<Result<HashMap<_, _>, _>>()` | SVC `service.rs` → `generate_menu` | Iterator of results transposed into a result of a collection. |
| Closures capturing environment | SVC `service.rs` → `bounded_map(recipes.clone(), move |recipe| …)`; SVC `generation/coordinator.rs` → `f: Arc<F>` | Concurrency-safe shared closures. |
| `sort_by_key` with `Reverse` | SVC `repositories/testing.rs` → fake `list` and `submitted_totals` | Descending order. |
| Range iterator | LAB `lessons/09_iterators_closures.rs` → `(1..=10).filter(…).map(…)` | Lazy evaluation. |

## 9. Modules, crates, workspace, visibility

| Concept | Where | What happens |
|---|---|---|
| Virtual workspace | root `Cargo.toml` → `[workspace] members = ["crates/*", "labs/*", "services/*"]`, `[workspace.dependencies]` | Shared versions; one lockfile. |
| Library vs binary targets | SVC `Cargo.toml` → `[lib] name = "mealprep"` plus `[[bin]] mealprep`, `[[bin]] admin`, `default-run` | One library, two executables. |
| Module tree | SVC `src/lib.rs` → `api`, `cache`, `generation`, `repositories`, `service`; SVC `src/api/mod.rs` → `dto`, `health`, `ingredients`, `mealpreps` | Files map 1:1 to modules. |
| Re-exports | CR `domain/src/lib.rs` → `pub use entities::*; pub use ids::*; pub use ports::*;`; SVC `cache/mod.rs` → `pub use redis::RedisCache` | A flat public API over private modules. |
| Private modules with public items | CR `domain/src/lib.rs` → `mod entities;` etc. | Internals are hidden; symbols are reachable via re-export. |
| `#[path]` rename | LAB `lessons/mod.rs` → `#[path = "01_variables.rs"] pub mod variables;` | Numbered files, clean module names. |
| Test-only modules | Throughout: `#[cfg(test)] mod tests { … }` | Tests compile only in test builds. |
| Feature gating | SVC `Cargo.toml` → `[features] integration = []`; SVC `repositories/sqlx.rs` → `#[cfg(all(test, feature = "integration"))] mod tests` | DB tests never run in the default suite. |
| Dev-dependencies | SVC `Cargo.toml` → `tower`, `http-body-util` | Used only by handler tests (`ServiceExt::oneshot`). |
| Macro rules | CR `domain/src/entities.rs` → `macro_rules! string_enum` | Generates `as_str`, `Display`, `TryFrom<&str>` for four enums. |

## 10. Async, concurrency, `Send`, synchronization

| Concept | Where | What happens |
|---|---|---|
| Async runtime | SVC `main.rs` → `#[tokio::main]` | Tokio drives the HTTP service. |
| Async handler | SVC `api/*.rs` → `pub async fn …` | Axum handlers await the service. |
| `Send` futures | CR `domain/src/ports.rs` → `+ Send` on every returned future; SVC `api/mod.rs` → `R/C: Send + Sync + 'static` | Required because Axum spawns handler futures. |
| Task spawning | SVC `generation/coordinator.rs` → `JoinSet::spawn`, `bounded_map` | Scoring tasks run concurrently. |
| Bounded concurrency | SVC `generation/coordinator.rs` → `Semaphore`, `acquire_owned`, `_permit` | At most `GENERATION_MAX_CONCURRENCY` tasks at once. |
| Request coalescing | SVC `generation/coordinator.rs` → `run_once`, `Mutex<HashMap<Uuid, Shared>>`, `watch::channel` | Concurrent callers share one result. |
| Type erasure | SVC `generation/coordinator.rs` → `Shared = Arc<dyn Any + Send + Sync>` | Heterogeneous in-flight results in one map. |
| Mutex / lock guard | SVC `generation/coordinator.rs` → `self.in_flight.lock().await`; SVC `repositories/testing.rs` → `std::sync::Mutex` | Async vs blocking locks. |
| Atomic counters | SVC `repositories/testing.rs` → `Arc<AtomicUsize>`, `fetch_add`, `Ordering::SeqCst` | Cheap, lock-free assertions. |
| Channels | SVC `generation/coordinator.rs` → `watch::channel::<Option<Arc<T>>>`; SVC `main.rs` → `oneshot::channel::<()>` | Result broadcast and shutdown signal. |
| `select!` | SVC `main.rs` → `shutdown_signal` with `ctrl_c()` and SIGTERM | Either signal ends the process gracefully. |
| Timeouts | SVC `main.rs` → `tokio::time::timeout` around the shutdown drain | In-flight requests get bounded time. |
| Graceful shutdown | SVC `main.rs` → `with_graceful_shutdown` | Server drains before exit. |
| LAB async | LAB `lessons/13_async_tokio.rs` → `run` with overlapping sleeps | Cooperative concurrency. |

## 11. Serialization, HTTP types, macros

| Concept | Where | What happens |
|---|---|---|
| `Serialize` / `Deserialize` derive | CR `domain/src/entities.rs`, SVC `api/dto.rs` | Domain objects are JSON-ready; the cache stores `MealPrepDetail` as JSON. |
| Custom serde on a newtype | CR `domain/src/ids.rs` → manual `Serialize` (as `i64`), `Deserialize` (via `TryFrom`) | Integer IDR, never a float, never negative. |
| Serde attributes | CR `domain/src/entities.rs` → `#[serde(rename_all = "snake_case")]`; SVC `api/dto.rs` → `Option<T>` fields | JSON matches SQL values; optional inputs become `Option`. |
| Extractors | SVC `api/mealpreps.rs`, `api/ingredients.rs` → `State`, `Path`, `Query`, `Json` | Typed request parsing. |
| IntoResponse | CR `errors/src/lib.rs` → `AppError`; SVC `api/health.rs` → `(StatusCode, &'static str)` | Typed responses. |
| Counting macros | SVC `api/mealpreps.rs` tests → `json!`, `assert_eq!`; SVC `generation/coordinator.rs` → `tokio::join!` | Test ergonomics. |
| SQL migration macro | SVC `main.rs` → `sqlx::migrate!("./migrations")` | Embeds migration files at compile time. |

## 12. Unsafe and advanced topics (what is deliberately absent)

- No `unsafe` blocks anywhere in the workspace.
- No lifetimes beyond elision plus the one explicit `longest<'a>` lab lesson.
- No trait objects for the service itself: `MealPrepService<R, C>` is generic (static dispatch); the only `dyn` use is `Arc<dyn Any>` inside the coordinator.
- No `Rc`/`RefCell` in the service: `Arc` + `Mutex` are used because work crosses threads.
- No `async_trait` dependency: return-position `impl Future + Send` is used instead.

## 13. Quick index — "find me an example of X"

| Task | Start here |
|---|---|
| See a `mut` binding | SVC `service.rs` → `submit`, `set_budget` |
| See ownership move | SVC `service.rs` → `generate_menu(prep: MealPrep)`; LAB `04_ownership.rs` |
| See `&mut` borrow | SVC `service.rs` → `choose`; LAB `05_borrowing.rs` |
| See a lifetime annotation | LAB `06_lifetimes.rs` → `longest` |
| See a trait with async methods | CR `domain/src/ports.rs` |
| See two implementations of one trait | SVC `repositories/sqlx.rs` and `repositories/testing.rs` |
| See generics with bounds | SVC `service.rs` → `MealPrepService<R, C>` |
| See `Arc` + `Mutex` | SVC `generation/coordinator.rs` |
| See a closure sent to a task | SVC `service.rs` → `bounded_map` closure |
| See `TryFrom` / `From` | CR `domain/src/ids.rs`; SVC `api/dto.rs` |
| See a macro | CR `domain/src/entities.rs` → `string_enum!` |
| See `Result` → HTTP | CR `errors/src/lib.rs` → `IntoResponse` |
| See checked arithmetic | CR `domain/src/ids.rs`; SVC `generation.rs` → `estimate_cost` |
| See a test using fakes | SVC `service.rs` → `#[cfg(test)] mod tests` |
