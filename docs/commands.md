# Commands & Runbook

Every command you need for this workspace, in one place. Commands run from the repo root
(`/…/rustcode`) unless noted.

## 0. Prerequisites

- Rust stable (edition 2024; tested with 1.100).
- PostgreSQL and Redis: either via Docker (`docker compose`) or local services.
- Optional: `sqlx-cli` for running migrations by hand (see §3).

## 1. Environment

```bash
cp .env.example .env
```

The `mealprep` service and the `admin` CLI load `.env` automatically at startup (via
`dotenvy`); real environment variables still take precedence. Export a value when you want
to override the file:

```bash
export DATABASE_URL=postgres://mealprep:mealprep@localhost:5432/mealprep_rust
export REDIS_URL=redis://localhost:6379
```

> The Rust project uses its own `mealprep_rust` database. The `mealprep` database on this
> machine belongs to the earlier Go project and must not be reused or migrated.

## 2. Infrastructure

With Docker:

```bash
docker compose up -d db redis     # postgres:16 + redis:7
docker compose ps
docker compose down              # keep the named volume
docker compose down -v           # also delete the database volume
```

Without Docker (local PostgreSQL, Homebrew example):

```bash
brew services start postgresql@17
brew services start redis
createuser --createdb mealprep                                    # once
createdb -O mealprep mealprep_rust                                 # once
psql postgres://mealprep:mealprep@localhost:5432/mealprep_rust -c 'select 1'
```

## 3. Migrations

The six migration files live in `services/mealprep/migrations/` (`001_create_ingredients.sql`
… `006_seed_recipes.sql`).

### Option A (default): let the service apply them

`services/mealprep/src/main.rs` calls `sqlx::migrate!("./migrations")` at startup. Just run
the service and it applies any pending migration before listening:

```bash
cargo run -p mealprep
```

Migrations are **embedded at compile time**, so after adding or editing a migration file,
rebuild (`cargo build -p mealprep` / re-run) before starting.

### Option B: run them explicitly with `sqlx-cli`

`sqlx-cli` is not installed on this machine by default. Install it once:

```bash
cargo install sqlx-cli --no-default-features --features postgres
```

Then, with `DATABASE_URL` exported:

```bash
# Create the database if it does not exist yet
sqlx database create

# Apply every pending migration
sqlx migrate run --source services/mealprep/migrations

# Show applied / pending state
sqlx migrate info --source services/mealprep/migrations

# Add a new, timestamped migration (prefer the existing 00N_ naming for this repo)
sqlx migrate add --source services/mealprep/migrations add_some_index

# Dev only: revert the most recently applied migration
sqlx migrate revert --source services/mealprep/migrations
```

### What has been applied

`sqlx` records history in the `_sqlx_migrations` table:

```bash
psql "$DATABASE_URL" -c 'select version, description, success from _sqlx_migrations order by version;'
```

Current state of `mealprep_rust` on this machine: versions 1–6, all successful.

### Rules

- Never edit a migration that has already been applied: `sqlx` checksums it and refuses to run
  (`migration … was previously applied but has been modified`). Add a new migration instead.
- Never apply migrations to the Go project's `mealprep` database.
- Migrations are forward-only in this project; `revert` is a local development aid.

## 4. Build and check

```bash
cargo check --workspace                 # fast type check, no DB needed
cargo build --workspace                # debug build
cargo build --release --workspace      # release build
cargo check -p mealprep --bins         # service + admin binaries
```

## 5. Run

```bash
# HTTP service (applies migrations, then listens on HTTP_PORT, default 9001)
cargo run -p mealprep

# Catalog admin CLI
cargo run -p mealprep --bin admin -- seed-ingredients
cargo run -p mealprep --bin admin -- add-price \
  --name bayam --price-idr 25 --effective-from 2026-12-09T00:00:00Z

# Rust fundamentals lab: list lessons, or run one
cargo run -p rust-fundamentals
cargo run -p rust-fundamentals -- ownership
```

Quick check of a running service:

```bash
curl -s localhost:9001/health/live
curl -s localhost:9001/health/ready
```

Stop it with Ctrl-C (SIGINT) or SIGTERM: both drain in-flight requests, bounded by
`SHUTDOWN_TIMEOUT_SECS`.

## 6. Tests

```bash
cargo test --workspace                                    # everything that needs no infra
cargo test -p mealprep --lib                              # service unit tests
cargo test -p rust-fundamentals                           # 13 lab lessons
cargo test -p common-config -p mealprep-domain            # a subset

# Integration tests (real PostgreSQL; feature-gated)
DATABASE_URL=postgres://mealprep:mealprep@localhost:5432/mealprep_rust \
  cargo test -p mealprep --features integration
```

`sqlx::test` creates and drops its own temporary databases, so the integration run needs a
role with `CREATEDB` and does not modify your dev data.

## 7. Quality gates

```bash
cargo fmt --all                 # format
cargo fmt --all -- --check      # CI check
cargo clippy --workspace --all-targets -- -D warnings
```

## 8. API and docs

```bash
# OpenAPI contract (source of truth)
docs/openapi.yaml

# Generated rustdoc for every crate
cargo doc --workspace --no-deps --open
```

Human docs: `docs/api.md` (HTTP API guide), `docs/system-design.md` (operations view),
`docs/rust-concepts.md` (Rust rules → code), `docs/code-walkthrough.md` (roadmap tour),
`docs/README.md` (index).

## 9. Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| `relation "ingredients" already exists` | Pointed at the Go project's `mealprep` DB | Use `mealprep_rust` (or a fresh DB) |
| `permission denied for database …` in `sqlx::test` | Role does not own the database | `psql -d postgres -c 'ALTER DATABASE mealprep_rust OWNER TO mealprep;'` |
| `migration … was previously applied but has been modified` | Edited an applied migration | Restore the file or add a new migration; in dev you may reset the DB |
| `password authentication failed` | Wrong role/password | Match `DATABASE_URL` to the role you created |
| Service exits: `database not ready` / connection refused | PostgreSQL not running / wrong URL | Start it (`docker compose up -d db` or brew) and check `DATABASE_URL` |
| Service warns `redis unavailable at startup` | Redis not running | It still serves (no cache). Start Redis to restore caching |
| `docker: command not found` / daemon error | Docker not installed or not running | Use local PostgreSQL/Redis instead (§2) |
| Port already in use | Another process on `HTTP_PORT` | `HTTP_PORT=3100 cargo run -p mealprep` |
