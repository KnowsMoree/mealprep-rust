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
| Shutdown | `ctrl_c` + `with_graceful_shutdown` + bounded wait | `main.rs` | `SHUTDOWN_TIMEOUT_SECS` (10) |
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

## How to add the next service

1. Create `services/<name>` with a `Cargo.toml` depending on `common-config`,
   `common-errors`, `common-telemetry` and `mealprep-domain` (or a new domain crate).
2. Reuse `AppConfig`, `AppError` and `init_tracing`; do not copy them.
3. Own your schema and migrations. Never share another service's (or the Go project's) database.
4. Add routes and merge `health_router`.
5. Add infrastructure to `docker-compose.yml` only if the service needs it.
6. Test with fakes by default; put DB tests behind the `integration` feature.
7. Add a section to `docs/code-walkthrough.md` and the OpenAPI contract.

Candidate services from the story, in the order they would be added:

1. **Shopping-list service** — aggregates the seven days into one buy list after submission.
2. **Ingredient/price catalog service** — owns materials and price history (today inside `mealprep`).
3. **Recipe catalog service** — owns Indonesian recipes and their requirements (today seeded).
4. **Weekly scheduler / reminder worker** — initiates next week's prep and nudges daily choices.
5. **Spend analytics service** — budget vs estimate across submitted weeks.
