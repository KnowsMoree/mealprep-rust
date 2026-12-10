# System Design — MealPrep Learning Workspace

The design rationale is in
`docs/superpowers/specs/2026-12-09-mealprep-learning-workspace-design.md`. This file is the
operations view: what is bounded, what fails, and how the next service is added.

## Request path

```mermaid
flowchart TB
    client[HTTP client] --> layers["tower-http: request-id, trace, timeout, 1 MB body limit"]
    layers --> router[Axum router]
    router --> health["/health/live, /health/ready"]
    router --> api["meal-prep + catalog handlers"]
    api --> svc["MealPrepService&lt;R, C&gt;"]
    svc --> coord[GenerationCoordinator]
    svc --> cache[(Redis: detail cache + leases)]
    svc --> repo[(SQLx repositories)]
    repo --> pg[(PostgreSQL)]
    cache -. "unavailable: degrade" .-> pg
```

## Resources and limits

| Concern | Mechanism | Where | Value |
|---|---|---|---|
| DB connections | `PgPool` max size, acquire timeout, idle/max lifetime | `main.rs`, `crates/config` | `DATABASE_MAX_CONNECTIONS` (10), 5s acquire, 60s idle, 30m lifetime |
| Expensive work | `Semaphore` + `JoinSet` | `generation/coordinator.rs` | `GENERATION_MAX_CONCURRENCY` (4) |
| Duplicate generation | in-process coalescing + Redis lease + DB guard | `GenerationCoordinator::run_once`, `MealPrepService::generate` | one run per prep; 7 existing days short-circuit |
| Cache | Redis `GET` / `SET ... EX` / `DEL` | `cache/redis.rs`, `MealPrepService::detail` | `CACHE_TTL_SECS` (300), detail only |
| Slow clients | timeout + body limit layers | `main.rs` | `REQUEST_TIMEOUT_MS` (5000), 1 MB |
| Observability | `tracing`, `TraceLayer`, `x-request-id` set/propagate | `crates/telemetry`, `main.rs` | `LOG_FILTER`, `LOG_JSON` |
| Shutdown | SIGINT + SIGTERM + `with_graceful_shutdown` + bounded drain | `main.rs` | `SHUTDOWN_TIMEOUT_SECS` (10) |
| Health | live = process; ready = `SELECT 1` | `api/health.rs` | 200 / 500 |
| Config | env-only, validated once, fail fast | `crates/config` | `AppConfig::from_env` |
| Migrations | embedded `sqlx::migrate!`, run at startup | `services/mealprep/migrations` | 6 files |
| Tests | unit with fakes; `sqlx::test` behind a feature | `repositories/testing.rs`, feature `integration` | default suite needs no DB/Redis |

## Failure modes

| Failure | Behaviour | Where |
|---|---|---|
| Redis down | at startup: warns and runs with a no-op cache; at runtime: `get` misses and the DB answers, `set`/`delete`/`release` log and continue, `acquire` fails open | `cache/mod.rs`, `cache/redis.rs` |
| PostgreSQL down | startup fails fast; readiness returns 500 while running | `main.rs`, `health::ready` |
| Two concurrent generates | one scoring run; the other coalesces or reads the seven days | `GenerationCoordinator`, DB guard |
| Duplicate rows on race | `ON CONFLICT (meal_prep_id, day_date) DO NOTHING` | `repositories/sqlx.rs` |
| Submit twice | 409 `ALREADY_SUBMITTED` | `MealPrepService::submit` |
| Submit with fewer than 7 chosen | 409 `INCOMPLETE_MENU` | `MealPrepService::submit` |
| Negative budget | 400 `INVALID_BUDGET` | `api/dto.rs` |
| Zero budget | allowed; every day is `over_budget` | `generation.rs` |
| Price change after initiation | frozen snapshot price is used | `MealPrepService::generate`, `meal_prep_ingredients` |
| No feasible recipe | 409 `NO_FEASIBLE_RECIPE` | `generation::propose_menu` |
| Unreadable cache entry | ignored, database read | `MealPrepService::detail` |
| Migration failure | startup aborts with the SQL error | `main.rs` |

## API contract

`docs/openapi.yaml` is the complete contract: every route, request/response schema, the error
envelope and the stable error codes. Quick summary:

- `POST /api/v1/meal-preps` → 201 draft; `GET /api/v1/meal-preps` → filtered list.
- `POST /{id}/menu/generate`, `GET /{id}/menu`, `POST /{id}/days/{date}/choose`,
  `POST /{id}/submit`, `PUT /{id}/budget`, `GET /{id}` (cached detail),
  `GET /budget-suggestion?owner=…`.
- `GET/POST /api/v1/ingredients`, `POST /api/v1/ingredients/{id}/prices`, `GET /api/v1/recipes`.
- `GET /health/live`, `GET /health/ready`.
- Errors: `{"error": {"code": "…", "message": "…"}}`; 400 bad input, 404 missing, 409 invalid
  transition, 500 internal.

## Local development

```bash
docker compose up -d db redis
cp .env.example .env
cargo run -p mealprep
cargo run -p mealprep --bin admin -- add-price --name bayam --price-idr 25 --effective-from 2026-12-09T00:00:00Z
DATABASE_URL=postgres://mealprep:mealprep@localhost:5432/mealprep_rust cargo test -p mealprep --features integration
```

`cargo test --workspace` needs neither database nor Redis.

## Component responsibilities (file level)

| Layer | File(s) | Responsibility | Must NOT do |
|---|---|---|---|
| Config | `crates/config/src/lib.rs` | Parse env once, validate (positive limits, boolean `LOG_JSON`), fail fast | Read env during requests |
| Errors | `crates/errors/src/lib.rs` | One error type, stable codes, JSON `IntoResponse` | Leak SQLx/Redis errors to clients |
| Telemetry | `crates/telemetry/src/lib.rs` | Install filter and JSON/pretty subscriber | Panic when the subscriber is already set |
| Domain | `crates/domain/src/{ids,entities,ports}.rs` | Value objects, entities, ports | Depend on SQLx, Axum or Redis |
| Generation | `services/mealprep/src/generation.rs` | Pure cost/scoring; deterministic, no I/O | Hit the DB or produce random order |
| Coordinator | `services/mealprep/src/generation/coordinator.rs` | Coalesce duplicate work, bound concurrency | Hold a `Mutex` guard across an `.await` that needs it again |
| Service | `services/mealprep/src/service.rs` | Use cases, state transitions, cache policy | Know HTTP or SQL |
| Repositories | `services/mealprep/src/repositories/{sqlx,testing}.rs` | Implement ports; map SQL rows and errors | Contain business rules |
| Cache | `services/mealprep/src/cache/{mod,redis}.rs` | Detail cache, leases, graceful degradation | Turn a cache outage into a request error |
| API | `services/mealprep/src/api/` | Extractors, DTO validation, route table | Implement business logic |
| Bootstrap | `services/mealprep/src/main.rs` | Pool, migrations, layers, signals, serve | Read request bodies itself |
| Admin | `services/mealprep/src/bin/admin.rs` | Catalog CLI (seed, add price) | Duplicate migration UUIDs |

## Data model (PostgreSQL)

| Table | Key columns | Constraints / indexes | Purpose |
|---|---|---|---|
| `ingredients` | `id UUID PK`, `name`, `category`, `unit`, `available`, `region` | CHECK on `category` and `unit` | Catalog; region `id` |
| `ingredient_prices` | `id UUID PK`, `ingredient_id FK`, `price_per_unit_idr BIGINT`, `effective_from TIMESTAMPTZ` | `price >= 0`; index `(ingredient_id, effective_from DESC, id DESC)` | Append-only price history; latest by `(effective_from, id)` |
| `recipes` | `id UUID PK`, `name`, `description`, `tags TEXT[]` | — | ~20 seeded Indonesian recipes |
| `recipe_ingredients` | `(recipe_id FK, ingredient_id FK) PK`, `quantity INTEGER > 0` | composite PK | One-serving requirements |
| `meal_preps` | `id UUID PK`, `owner`, `week_start DATE`, `budget_idr BIGINT NULL`, `status`, `estimated_total_idr`, `created_at`, `submitted_at` | CHECK on `status`, `budget >= 0`; indexes `(owner, week_start DESC)` and partial `(owner, submitted_at DESC)` | Prep header/state |
| `meal_prep_ingredients` | `(meal_prep_id FK, ingredient_id) PK`, name/unit/price snapshots | — | Price freeze at initiation |
| `meal_prep_days` | `id UUID PK`, `meal_prep_id FK`, `day_date`, `recipe_id FK NULL`, `status`, `estimated_cost_idr`, `over_budget`, `chosen_at` | `UNIQUE (meal_prep_id, day_date)`, CHECK on `status` | Exactly seven rows per prep |

All enums are `TEXT` with CHECK constraints; money is `BIGINT` (never `float`); timestamps are
`TIMESTAMPTZ`. Migrations `001`–`006` are embedded via `sqlx::migrate!` and run at startup.
SQLx queries are runtime-checked (`query_as`), so `cargo check` needs no database.

## Request lifecycle

1. `tower-http` assigns `x-request-id`, starts a trace span, applies the 1 MB body limit
   and 5 s request timeout.
2. Axum extracts typed `State`/`Path`/`Query`/`Json`; DTO conversion rejects bad input with
   400 `INVALID_*` **before** the service is called.
3. `MealPrepService` loads state through the repository ports, applies the transition rules
   and returns domain objects or `AppError`.
4. `sqlx` repositories keep the SQL in one place; `Cache` calls never fail a request.
5. `IntoResponse` turns `AppError` into the common JSON envelope.

Generation specifically: load prep → short-circuit if seven days exist (and heal a stale
status) → acquire lease → read frozen snapshot → fetch recipe requirements through the
bounded `JoinSet` → score deterministically → insert days in one transaction → mark
`menu_generated` → release lease → invalidate `cache:{id}`.

## Concurrency and transaction boundaries

- **Safe to concurrent:** detail reads (cache then DB), list reads, catalog reads.
- **Coalesced:** generate within a process (`run_once`); across processes the Redis lease
  returns `409 GENERATION_IN_PROGRESS`. The DB `UNIQUE` constraint plus `ON CONFLICT DO NOTHING`
  is the final row-count guard.
- **Conditional writes:** `mark_submitted` uses
  `WHERE id = $1 AND status <> 'submitted'` and maps `rows_affected == 0` to 409, so two
  concurrent submits cannot both succeed. Budget/estimate updates touch only their own
  columns, so a stale copy cannot overwrite `status` or `submitted_at`.
- **Transactions:** `insert_snapshot` and `insert_days` each run in one `pool.begin()`;
  readers never observe a half-written snapshot or menu.
- **Known limit:** days-insert + prep-status update and the per-day budget recompute loop are
  separate operations; a crash between them can leave a stale status or some stale
  `over_budget` flags until the next call heals them. This is deliberate in v1 (no unit-of-work
  port); the next call self-heals the status and recomputes all flags.
- **Locks:** the coordinator's `Mutex` guard is dropped before awaiting a coalesced result;
  test fakes use `std::sync::Mutex` only for short, non-awaited mutations.

## Configuration reference

All keys come from the process environment, parsed once in `AppConfig::parse` (a pure
key/value function, so tests never touch the environment). The binaries load a local `.env`
at startup via `dotenvy`, and real environment variables win over it. `DATABASE_URL` and
`REDIS_URL` are required.

| Key | Default | Validation |
|---|---|---|
| `HTTP_HOST` | `0.0.0.0` | string |
| `HTTP_PORT` | `9001` | parses as `u16` |
| `LOG_FILTER` | `info` | tracing env-filter directive |
| `LOG_JSON` | `false` | `true/1/yes` or `false/0/no`; anything else is an error |
| `DATABASE_MAX_CONNECTIONS` | `10` | parses as `u32`, must be `> 0` |
| `GENERATION_MAX_CONCURRENCY` | `4` | parses as `usize`, must be `> 0` |
| `CACHE_TTL_SECS` | `300` | parses as `u64`, must be `> 0` |
| `REQUEST_TIMEOUT_MS` | `5000` | parses as `u64`, must be `> 0` |
| `SHUTDOWN_TIMEOUT_SECS` | `10` | parses as `u64`, must be `> 0` |

## Observability

- `tracing` spans from `TraceLayer` carry the `x-request-id` set by `SetRequestIdLayer` and
  echoed by `PropagateRequestIdLayer`.
- `LOG_FILTER` lets you scope logs, e.g. `info,mealprep=debug`; `LOG_JSON=true` switches to
  JSON for log aggregators.
- Warnings mark degraded paths: Redis unavailable (startup and per-call), unreadable cache
  entry, failed invalidation, failed lease, graceful-shutdown timeout.
- Errors are logged, never returned as raw driver messages.

## Test matrix

| Suite | Command | Infrastructure | Pins |
|---|---|---|---|
| Unit (30 tests in `mealprep`) | `cargo test -p mealprep --lib` | none | state transitions, generation, cache behaviour, handler validation, coordinator |
| Config (2), errors (1), telemetry (1), domain (2) | `cargo test --workspace` | none | config validation, error mapping, filter parsing, `Idr` and enums |
| Lab (13) | `cargo test -p rust-fundamentals` | none | every Rust-fundamentals lesson |
| Integration (32 tests total with the feature: 30 unit + 2 DB tests) | `DATABASE_URL=… cargo test -p mealprep --features integration` | PostgreSQL | price tie-break, conditional submit, real schema |
| Format/lint | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` | none | style and lint gates |

## Capacity/back-of-envelope

At the configured defaults, one process uses at most 10 DB connections and 4 concurrent
requirement-fetch tasks per generation. One generation is 7 cheap in-memory scoring decisions
plus one transaction, so it is I/O-bound, not CPU-bound. A prep is 1 header row + 1 snapshot
row per ingredient (~20) + 7 day rows; the cached detail JSON is a few kilobytes. The 1 MB
request limit is generous for all current request bodies (all are small JSON).

## Deployment and operations

```bash
docker compose up -d db redis      # postgres:16 + redis:7, named DB volume
cp .env.example .env               # all keys, local defaults
cargo run -p mealprep              # migrates, then serves
cargo run -p mealprep --bin admin -- seed-ingredients
```

- The service fails fast if PostgreSQL is unreachable or migrations fail; it starts with a
  no-op cache if Redis is unreachable and logs the fact.
- SIGINT and SIGTERM both drain requests; in-flight work gets at most
  `SHUTDOWN_TIMEOUT_SECS` before exit.
- Rollback is straightforward: stop the process, drop the `mealprep_rust` database; the Go
  project's `mealprep` database is never touched.

## Security posture

- No authentication or users by design; `owner` is caller-supplied and clients must supply
  it as a filter. Do not expose this service publicly without an external auth layer.
- Input validation is at the DTO boundary (negative money, pagination, owner, status).
- SQLx uses bind parameters everywhere; `QueryBuilder` is used only for optional filters,
  with all values bound.
- No secrets in the repo: `.env` is git-ignored, `.env.example` contains local defaults only.
- No `unsafe` Rust in the workspace.

## Decision log

| Decision | Rationale | Cost |
|---|---|---|
| Runtime-checked SQL | `cargo check` works with no DB; learning repo | Typo in SQL surfaces at runtime |
| Integer IDR newtype | Exact estimates, type-level non-negativity | No fractional currency |
| Native async ports + `impl Future + Send` | No `async_trait` dependency; Axum needs `Send` | Slightly more verbose trait signatures |
| Generic service over ports | Fakes in tests, SQLx in production | More type parameters |
| Detail-only cache | Arbitrary filter cache keys are hard to invalidate | List reads always hit DB |
| No-op cache fallback | Redis is not required for correctness | No cache while Redis is down |
| Conditional status writes | Prevents a racing request from reverting submitted state | A few targeted UPDATE statements |
| One service now, shared kernel crates | Adding a service is a new member | More files than a single crate |
| Separate `mealprep_rust` database | The `mealprep` database belongs to the Go project | Two local databases to manage |

## Adding the next service

1. Create `services/<name>` with a `Cargo.toml` depending on `common-config`,
   `common-errors`, `common-telemetry` and `mealprep-domain`.
2. Reuse `AppConfig`, `AppError` and `init_tracing`; never copy them.
3. Own a separate schema and migration set; never share another service's database.
4. Add routes and merge `health_router`.
5. Test with fakes by default; gate DB tests behind the `integration` feature.
6. Update `docs/code-walkthrough.md`, `docs/rust-concepts.md`, `docs/api.md`,
   `docs/openapi.yaml` and this file.

Candidates from the story, in order: shopping-list, ingredient/price catalog, recipe
catalog, weekly scheduler/reminder worker, spend analytics.
