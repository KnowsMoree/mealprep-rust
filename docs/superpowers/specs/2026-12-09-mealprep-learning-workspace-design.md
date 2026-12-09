# MealPrep Learning Workspace — Design

Date: 2026-12-09
Status: draft (awaiting approval)

## Intent and why

Build a Rust learning project that is also a real, tidy service: a **meal-prep planner** that proposes a week of Indonesian meals from available ingredients and an approximate budget. The person using it initiates a prep, gets a menu, chooses day by day, then submits; the result is stored in PostgreSQL and can be queried later.

The reason it exists is twofold, and both matter:

1. Learn Rust along the path in the video *How to Learn Rust in 2026 (Step by Step Roadmap)* (Byte Without Bite), from fundamentals through ownership, idiomatic Rust, tooling, concurrency/async, and the backend stack.
2. Have a **system-design-shaped** codebase: resource-conscious, observable, testable, and structured so more microservice use cases can be added later without rewriting the first one.

The repo today is a bare starter (`Hello, world!` in `src/main.rs`, no dependencies). `docs/context.md` holds the original use-case notes; point 7 describes an earlier implementation of the **same story in Go**. This workspace is the Rust continuation of that work: it keeps the same domain vocabulary, flow, PostgreSQL and Redis, but is written in Rust for learning. The Go project is prior art, not a dependency.

## Goals

- A working HTTP service implementing the flow in `docs/context.md`.
- Every major topic from the roadmap video has a concrete, runnable home in the repo — either in the service or in a lab exercise — and a doc entry pointing at it.
- Enterprise-minded resource handling: bounded DB pool, bounded generation concurrency, timeouts, Redis cache with TTL, idempotency, graceful shutdown, structured tracing, health checks, config from env, migrations, tests.
- Workspace layout that makes adding the next microservice a matter of adding a member, not restructuring the repo.
- Documentation: a brainstorming record with sequence diagrams, this design, a system-design/resource doc, and a single code walkthrough explaining the code and the Rust concepts it uses.

## Non-goals

- Authentication, users table, permissions, or a frontend.
- Kubernetes/Helm, service mesh, event streaming, multi-region.
- Splitting the meal-prep domain into several network services in this pass.
- Exact pricing: costs are approximate estimates rounded to the nearest 1,000 IDR, as the notes require.

## Anti-goals

- A learning crate that is a disconnected toy collection with no relation to the service.
- A service so abstract (layers of traits and factories) that the Rust lessons get lost in plumbing.

## Constraints and calls made

- Rust stable, edition 2024 (already in `Cargo.toml`); Cargo workspaces, no nightly.
- Local infrastructure only: PostgreSQL + Redis via `docker-compose.yml`, `.env.example` for config.
- Stack (my call, consistent with the video and the notes): Tokio + Axum + tower-http, SQLx with runtime-checked queries, Serde, `tracing`/`tracing-subscriber`, `redis` crate, `uuid`, `chrono`/`time`, `thiserror`, Clap for the admin CLI.
- Money is integer IDR (`i64`), not floats. A `Money`/`Idr` newtype enforces this.
- No auth: `owner` is a plain string supplied at creation and used as a filter.
- Menus and ingredient prices are seeded by migrations; the service also exposes endpoints to insert ingredients and prices.
- Compile-time-checked SQLx queries are deliberately avoided: runtime `query_as` keeps `cargo check` working without a live DB, which matters for a learning repo.
- Tests: pure unit tests need no infrastructure; DB integration tests use `sqlx::test` against the compose Postgres (documented, skippable when Docker is absent).

## Approaches considered

1. **Two-part workspace (chosen).** One real Axum/SQLx service, one lab crate for the fundamentals a CRUD service won't naturally exercise, plus shared crates for config/errors/telemetry/domain. Trade-off: more files and a little setup, but the service stays clean while every roadmap topic gets a real home. Shared crates are the seam for future microservices.
2. **Single service only.** Demonstrate everything inside meal-prep (threads for generation, `Arc`/`Mutex` for caches). Trade-off: fewest files, but concurrency and beginner concepts feel bolted onto business code.
3. **Enterprise service only.** Production-shaped service with no exercises; learning covered in prose. Trade-off: best portfolio piece, weakest curriculum.

A fourth idea — scaffolding several microservices now — was rejected for this pass: the human partner confirmed meal-prep is the first service and the others come later.

### Related services from the story (candidates for later, not built now)

The earlier Go implementation covered the same notes; these are the pieces the story implies but neither this design nor a basic CRUD service fully delivers. They are the natural next members of the workspace, in the order I'd add them:

1. **Shopping-list service** — after submission, aggregate the seven days' ingredients into one buy list (quantity per ingredient, estimated total). This is the missing tail of the story: meal prep decides *what to eat*, but never produces *what to buy*. Smallest and most obviously useful; could start as an endpoint inside `mealprep` and be extracted later.
2. **Ingredient/price catalog service** — owns materials and price history. Point 13 of the notes explicitly calls for inserting material prices; today that lives inside `mealprep`. First clean extraction when a second service is wanted, because generation already depends on its data.
3. **Recipe catalog service** — owns Indonesian recipes and their ingredient requirements. Today recipes are migration-seeded; a CRUD service would let the user grow the catalog, which the "Indonesian menus" note implies over time.
4. **Weekly scheduler / reminder worker** — initiates next week's prep and nudges the user to choose day by day. The story has a weekly cadence and day-by-day choosing but nothing that drives it; a worker with Redis-backed idempotency fits the existing design.
5. **Spend analytics service** — reports budget vs estimate across submitted weeks. The budget-suggestion endpoint is a thin version of this; analytics is the fuller story behind note 12.

Kept as future work in `docs/system-design.md`, with a "how to add the next service" recipe. None of these change the current API contract or require the Go project to be running.

## Architecture

Virtual workspace at the repo root. Members:

```
rustcode/
├── Cargo.toml                 # [workspace] members, shared deps
├── docker-compose.yml         # postgres:16 + redis:7
├── .env.example
├── crates/
│   ├── config/                # AppConfig from env, validated at startup
│   ├── errors/                # AppError + Result + IntoResponse mapping
│   ├── telemetry/             # tracing init, request-id layer
│   └── domain/                # entities, value objects, repository/cache traits (ports)
├── services/
│   └── mealprep/
│       ├── Cargo.toml
│       ├── migrations/        # schema + Indonesian menu/ingredient seed
│       ├── src/
│       │   ├── main.rs        # config -> telemetry -> pool -> redis -> router -> serve
│       │   ├── api/           # routes, extractors, DTOs, error mapping
│       │   ├── generation/    # menu proposal, budget estimate, bounded concurrency
│       │   ├── repositories/  # SQLx implementations of domain traits
│       │   ├── cache.rs       # Redis cache + idempotency keys
│       │   └── bin/admin.rs   # Clap CLI: seed ingredients/prices
│       └── tests/             # sqlx::test integration tests
├── labs/
│   └── rust-fundamentals/     # numbered lessons + tests, Clap runner
└── docs/
    ├── context.md             # existing notes (unchanged)
    ├── brainstorming.md       # decisions + Mermaid diagrams
    ├── system-design.md       # resource/ops design
    ├── code-walkthrough.md    # all code explained, mapped to roadmap topics
    └── superpowers/specs/     # this document
```

`crates/domain` is the shared kernel future services import. New services go under `services/<name>` and reuse config/errors/telemetry/domain rather than copying them. HTTP calls between future services are a later decision; no such calls exist now.

## Data model (PostgreSQL)

- `ingredients`: id, name, category (`vegetable|protein|carb|spice|other`), unit, available, region.
- `ingredient_prices`: id, ingredient_id FK, price_per_unit_idr, effective_from — append-only; "current" = latest by effective_from.
- `recipes`: id, name, description, tags, is_indonesian, typical_servings.
- `recipe_ingredients`: recipe_id FK, ingredient_id FK, quantity — the recipe's requirement for one serving.
- `meal_preps`: id, owner, week_start (date), budget_idr nullable, status (`draft|menu_generated|submitted`), estimated_total_idr, created_at, submitted_at.
- `meal_prep_ingredients`: meal_prep_id FK, ingredient_id, name_snapshot, unit_snapshot, price_snapshot_idr — the material snapshot taken at initiation, so estimates stay stable if prices later change.
- `meal_prep_days`: id, meal_prep_id FK, day_date, recipe_id FK nullable, status (`proposed|chosen`), estimated_cost_idr, over_budget, chosen_at. Exactly seven rows per prep.

Migrations also seed ~20 common Indonesian ingredients with plausible prices and ~20 recipes (e.g. nasi goreng, ayam rendang, sayur asem, tempe orek, soto ayam, gado-gado), with their ingredient requirements.

## API surface

| Method | Path | Purpose |
|---|---|---|
| POST | `/api/v1/meal-preps` | initiate draft: `owner`, `week_start`, optional `budget_idr`, optional region; snapshot available ingredients + current prices |
| POST | `/api/v1/meal-preps/{id}/menu/generate` | propose 7 days from snapshot and budget; idempotent per prep |
| GET | `/api/v1/meal-preps/{id}/menu` | list proposed/chosen days |
| POST | `/api/v1/meal-preps/{id}/days/{date}/choose` | choose a recipe for one day; recompute estimate |
| POST | `/api/v1/meal-preps/{id}/submit` | require all 7 days chosen; mark submitted; store total |
| PUT | `/api/v1/meal-preps/{id}/budget` | set/change budget before *or after* submission; recompute |
| GET | `/api/v1/meal-preps/budget-suggestion?owner=…` | suggested budget derived from the owner's past submitted preps |
| GET | `/api/v1/meal-preps` | list by owner / date range / status, with pagination |
| GET | `/api/v1/meal-preps/{id}` | detail (cached in Redis) |
| GET/POST | `/api/v1/ingredients` | list / insert material |
| POST | `/api/v1/ingredients/{id}/prices` | insert a new price |
| GET | `/api/v1/recipes` | list available recipes |
| GET | `/health/live`, `/health/ready` | liveness / readiness (DB + Redis checks) |

Validation: bad input → 400 with a stable error code; missing prep → 404; invalid state transition (e.g. submit twice) → 409; internal failure → 500. All errors go through `AppError`, never raw `println!` inside handlers.

### State and idempotency decisions (builder-check resolutions)

- **Budget changes do not re-run generation.** `PUT /budget` recalculates `estimated_total_idr` and each day's `over_budget` from the existing seven choices, using the ingredient price snapshot. Status is unchanged: a submitted prep stays submitted; a draft stays draft. Regenerating a menu is always an explicit, separate call. This keeps the state machine small and matches the note that the estimate is approximate and based on each day's materials.
- **Repeat submit is a 409**, not a success. Idempotency keys are only used to coalesce *concurrent in-flight* generate/submit calls (Redis `SET NX EX`, released or expired after completion); once a request has completed, a second submit hits the DB status guard and returns 409.
- **Second generate is a no-op that returns the existing menu (200).** If seven days already exist, generation is skipped regardless of TTL expiry or process restart, with a DB status guard in addition to the in-process coordinator. There is no `regenerate` endpoint in v1 — a builder addition later, if wanted.
- **Only `GET /meal-preps/{id}` detail is cached in Redis in v1.** The filtered/paginated list always reads PostgreSQL (cache keys for arbitrary filters are deferred). Mutations invalidate `cache:{id}`. The sequence diagram below reflects this.
- **Quantities and prices are integers.** `recipe_ingredients.quantity` is an integer count in the ingredient's `unit` (`piece | gram | ml`); `ingredient_prices.price_per_unit_idr` is IDR for one such unit, and `meal_prep_ingredients.price_snapshot_idr` is the same. Cost = `quantity × price`; no fractional arithmetic. Seed data uses `piece` for countable items and `gram` with per-gram prices for produce/protein.
- **Budget suggestion is in v1** (from the human partner). `GET /meal-preps/budget-suggestion?owner=…` averages `estimated_total_idr` over the owner's last 5 submitted preps, rounded to the nearest 1,000 IDR, returning `{ suggested_budget_idr, based_on }`; with no history it returns `200` with `suggested_budget_idr: null, based_on: 0`. It is a suggestion only — `budget_idr` remains caller-supplied on create/update. Queries are read-only, so no cache entry or invalidation is involved.

## Generation logic and where the Rust topics land

- Initiation snapshots ingredients + prices into Postgres (the "materials are generated after initiation" note).
- Generation scores recipes against the snapshot: require all recipe ingredients available, compute `quantity × price_snapshot`, skip a recipe already used that week, prefer cost ≤ daily budget (weekly budget / 7). If nothing fits, propose the cheapest feasible recipe and set `over_budget = true`. Estimate is rounded to the nearest 1,000 IDR.
- Candidate scoring for the seven days runs concurrently via `tokio::task::JoinSet` with a `Semaphore` capped by `GENERATION_MAX_CONCURRENCY`; a `GenerationCoordinator` holding `Arc<Mutex<HashMap<PrepId, ...>>>` coalesces duplicate generate requests. These are real needs, not contrived demos, and cover threads/`Arc`/`Mutex`/async in the service.
- Domain types use newtypes (`Idr`), enums with methods, `TryFrom`, and `Result`; repositories and cache are traits with async methods; the service is generic over them (`MealPrepService<R, C>`) so tests can inject in-memory fakes. This covers ownership, borrowing, traits, generics, `Option`/`Result`, iterators/closures, modules/crates.
- `labs/rust-fundamentals` covers the remaining roadmap steps explicitly: variables/mutability, control flow/`match`/expressions, structs/enums/methods, ownership, borrowing, lifetimes, error handling, traits/generics, iterators/closures, modules/crates, threads, `Arc`/`Mutex`, async/Tokio. Each lesson has a `run()` and assertions; `cargo run -p rust-fundamentals -- <lesson>` uses Clap. The lab README maps each video topic to both the lesson and its service counterpart.
- Cargo/check/test/build/release, rustfmt (`cargo fmt --check`), Clippy (`cargo clippy -- -D warnings`), docs.rs/crates.io reading habits, and tests are part of the verification workflow and documented.

## Enterprise/resource design

| Concern | Mechanism | Where |
|---|---|---|
| DB connections | `PgPool` max size, acquire timeout, idle/max lifetime from config | `main.rs`, `config` |
| Expensive work | `Semaphore` + `JoinSet`, request coalescing via `Arc<Mutex<…>>` | `generation/` |
| Cache | Redis `GET/SET EX` with TTL, DEL on mutation | `cache.rs` |
| Duplicate writes | Redis `SET NX EX` idempotency key | `cache.rs`, submit endpoint |
| Slow clients | tower-http timeout layer; HTTP body size limit | `main.rs` |
| Observability | `tracing` JSON in prod, pretty locally, request-id span per request | `telemetry/`, tower-http TraceLayer |
| Shutdown | `ctrl_c` + `with_graceful_shutdown` + bounded shutdown timeout | `main.rs` |
| Health | live = process; ready = DB ping + Redis ping | `api/health.rs` |
| Config | env-only, validated once at startup, fail fast | `config/` |
| Migrations | `sqlx migrate run`, migrations checked into the service | `migrations/` |
| Tests | unit (pure logic) + `sqlx::test` integration + fake repos | `tests/`, modules |

Full rationale, failure modes, and a "how to add the next service" section go in `docs/system-design.md` during implementation.

## Flow (Mermaid sequence diagram — also recorded in `docs/brainstorming.md`)

```mermaid
sequenceDiagram
    actor U as User
    participant API as MealPrep API (Axum)
    participant G as Generation Service
    participant DB as PostgreSQL
    participant R as Redis

    U->>API: POST /meal-preps (owner, week_start, budget?)
    API->>DB: insert draft
    API->>DB: snapshot available ingredients + current prices
    DB-->>API: draft + snapshot
    API-->>U: 201 draft

    U->>API: POST /meal-preps/{id}/menu/generate
    API->>R: SET generation:{id} NX EX (idempotency)
    API->>G: generate(week, snapshot, budget)
    G->>G: score candidates in parallel (JoinSet + Semaphore, Arc<Mutex>)
    G->>DB: insert 7 proposed days
    API-->>U: 200 proposed menu

    loop once per day
        U->>API: POST /meal-preps/{id}/days/{date}/choose
        API->>DB: mark chosen, recompute estimate
        API->>R: DEL cache:{id}
    end

    U->>API: POST /meal-preps/{id}/submit
    API->>DB: status=submitted, store total estimate
    API->>R: DEL cache:{id}
    API-->>U: 200 submitted

    opt budget changed later
        U->>API: PUT /meal-preps/{id}/budget
        API->>DB: update budget, recompute estimate
        API->>R: DEL cache:{id}
    end

    U->>API: GET /meal-preps?from&to
    API->>DB: query by week/date/status (list is not cached in v1)
    DB-->>API: rows
    API-->>U: 200 list

    Note over U,R: GET /meal-preps/{id} detail uses cache:{id} (GET, SET EX TTL, DEL on mutation)
```

## Deliverables and order

1. Workspace scaffolding + shared crates (config, errors, telemetry, domain).
2. Postgres schema, migrations, Indonesian seed data; docker-compose + `.env.example`.
3. mealprep service: repositories, initiation, generation, routes, budget/submit/query.
4. Redis cache/idempotency, timeouts, concurrency limits, graceful shutdown, health.
5. Labs crate with 13 lessons and tests.
6. Docs: `brainstorming.md` (this conversation + diagrams), `system-design.md`, `code-walkthrough.md`; roadmap-to-code mapping.
7. Verification: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, and a curl smoke test of the full flow.

The next step after approval is the implementation plan (writing-plans skill), then execution in small verifiable increments.
