# MealPrep API Documentation

The machine-readable contract is **`docs/openapi.yaml`** (OpenAPI 3.1). This page is the
human guide: conventions, error codes, state machine and a worked example for every route.

## Base URL and conventions

- Base URL: `http://localhost:3000` (configurable via `HTTP_HOST`/`HTTP_PORT`).
- JSON request bodies require `Content-Type: application/json`. `/health/live` returns plain text.
- IDs are UUID v4 strings. Dates are `YYYY-MM-DD`; datetimes are UTC naive strings such as
  `2026-12-10T06:48:09.744216`.
- Money is an **integer** number of rupiah (`Idr`, int64, `>= 0`). Costs are
  `quantity × price_per_unit_idr` and rounded to the nearest 1,000 IDR.
- Quantities are integers in the ingredient's unit: `piece | gram | ml`.
- No authentication: `owner` is a plain string supplied at creation and used as a filter.

### Error envelope

Every application error has the same shape:

```json
{ "error": { "code": "PREP_NOT_FOUND", "message": "meal prep … not found" } }
```

| HTTP | Codes | Meaning |
|---|---|---|
| 400 | `INVALID_BUDGET`, `INVALID_PRICE`, `INVALID_STATUS`, `INVALID_PAGINATION`, `INVALID_OWNER`, `RECIPE_UNAVAILABLE` | Bad input; `limit` must be 1–200, `owner` is required for suggestions. |
| 404 | `PREP_NOT_FOUND`, `DAY_NOT_FOUND`, `RECIPE_NOT_FOUND`, `INGREDIENT_NOT_FOUND` | Resource does not exist. |
| 409 | `INCOMPLETE_MENU`, `ALREADY_SUBMITTED`, `GENERATION_IN_PROGRESS`, `NO_FEASIBLE_RECIPE` | Invalid state or a concurrent request holds the lease. |
| 500 | `INTERNAL` | Repository/infrastructure failure; details are logged with the request id. |

### State machine

```
draft ──generate──> menu_generated ──submit (7 chosen days)──> submitted
  │                       │                                       │
  └─────────────── budget edit (PUT /budget): status never changes ─┘
```

- `generate` on `submitted` → 409 `ALREADY_SUBMITTED`.
- `generate` on an existing 7-day menu → 200 with the existing days (no re-scoring).
- `choose` on `submitted` → 409 `ALREADY_SUBMITTED`.
- `submit` with fewer than 7 chosen days → 409 `INCOMPLETE_MENU`.
- Repeat `submit` → 409 `ALREADY_SUBMITTED`.

### Caching and concurrency

- Only `GET /api/v1/meal-preps/{id}` is cached, key `cache:{id}`, TTL `CACHE_TTL_SECS`.
  Every mutation invalidates that key. Redis failures never cause a 500; the service falls
  back to PostgreSQL (and installs a no-op cache if Redis is down at startup).
- `generation:{id}` is a Redis `SET NX EX` lease. A losing concurrent generate gets
  409 `GENERATION_IN_PROGRESS`. An in-process coordinator coalesces duplicate calls
  within one process; a `UNIQUE (meal_prep_id, day_date)` DB constraint is the final guard.
- The list endpoint always reads PostgreSQL.

---

## Meal preps

### `POST /api/v1/meal-preps` — initiate a draft

Snapshots available ingredients and their current prices, so later price changes do not
alter the estimate.

```bash
curl -X POST localhost:3000/api/v1/meal-preps \
  -H 'content-type: application/json' \
  -d '{"owner":"smoke","week_start":"2026-12-10","budget_idr":70000,"region":"id"}'
```

Request fields: `owner` (required, string), `week_start` (required, date),
`budget_idr` (optional int64 `>= 0`), `region` (optional, default `"id"`).

Response `201`:

```json
{
  "id": "d09d8118-4eb7-44a1-921f-e9f3377eacd1",
  "owner": "smoke",
  "week_start": "2026-12-10",
  "budget": 70000,
  "status": "draft",
  "estimated_total": 0,
  "created_at": "2026-12-10T06:48:09.744216",
  "submitted_at": null
}
```

`400 INVALID_BUDGET` if `budget_idr < 0`.

### `GET /api/v1/meal-preps` — list

Query: `owner`, `from`, `to`, `status` (`draft|menu_generated|submitted`), `limit` (1–200,
default 50), `offset` (>= 0, default 0). Filtered by week, never cached.

```bash
curl 'localhost:3000/api/v1/meal-preps?owner=smoke&from=2026-12-01&limit=10'
```

Response `200`: array of `MealPrep`. `400 INVALID_STATUS`/`INVALID_PAGINATION` on bad input.

### `GET /api/v1/meal-preps/budget-suggestion` — suggested budget

`owner` is required (non-blank). Averages `estimated_total` over the owner's last five
submitted preps, rounded to 1,000.

```bash
curl 'localhost:3000/api/v1/meal-preps/budget-suggestion?owner=smoke'
```

Response `200`: `{ "suggested_budget_idr": 26000, "based_on": 2 }`; with no history:
`{ "suggested_budget_idr": null, "based_on": 0 }`. `400 INVALID_OWNER` if `owner` is missing.
This literal route is registered before `/{id}`.

### `POST /api/v1/meal-preps/{id}/menu/generate` — propose seven days

Uses the frozen snapshot and budget; scores candidates deterministically (cheapest within
`budget/7`, name tie-break, no repeats unless there are fewer feasible recipes than days).

```bash
curl -X POST localhost:3000/api/v1/meal-preps/$ID/menu/generate
```

Response `200`: array of seven `MealPrepDay` objects:

```json
[
  {
    "id": "…", "meal_prep_id": "…", "day_date": "2026-12-10",
    "recipe_id": "…", "status": "proposed",
    "estimated_cost": 4000, "over_budget": false
  }
]
```

Errors: `404 PREP_NOT_FOUND`; `409 ALREADY_SUBMITTED`, `GENERATION_IN_PROGRESS`,
`NO_FEASIBLE_RECIPE`. With budget 0 all days are `over_budget: true` (costs are positive).

### `GET /api/v1/meal-preps/{id}/menu` — list days

Response `200`: array of `MealPrepDay`. `404 PREP_NOT_FOUND`.

### `POST /api/v1/meal-preps/{id}/days/{date}/choose` — choose a recipe

```bash
curl -X POST "localhost:3000/api/v1/meal-preps/$ID/days/2026-12-10/choose" \
  -H 'content-type: application/json' -d '{"recipe_id":"…"}'
```

Response `200`: updated `MealPrepDay` with `status: "chosen"`, recomputed `estimated_cost`
and `over_budget`. Errors: `404 PREP_NOT_FOUND`/`DAY_NOT_FOUND`/`RECIPE_NOT_FOUND`;
`400 RECIPE_UNAVAILABLE` if the recipe needs an ingredient that was not available at
initiation; `409 ALREADY_SUBMITTED`.

### `POST /api/v1/meal-preps/{id}/submit` — submit

Requires all seven days chosen. Sets `status: submitted`, `submitted_at` and the total.

```bash
curl -X POST localhost:3000/api/v1/meal-preps/$ID/submit
```

Response `200`: updated `MealPrep`. `409 INCOMPLETE_MENU` or `ALREADY_SUBMITTED`; `404 PREP_NOT_FOUND`.

### `PUT /api/v1/meal-preps/{id}/budget` — set or change the budget

Allowed before **or after** submission. Recomputes each day's `over_budget` and the total
from the existing choices; never re-runs generation; status is unchanged.

```bash
curl -X PUT localhost:3000/api/v1/meal-preps/$ID/budget \
  -H 'content-type: application/json' -d '{"budget_idr":7000}'
```

Response `200`: updated `MealPrep`. `400 INVALID_BUDGET`; `404 PREP_NOT_FOUND`.

### `GET /api/v1/meal-preps/{id}` — cached detail

```bash
curl localhost:3000/api/v1/meal-preps/$ID
```

Response `200`:

```json
{
  "prep": { "id": "…", "status": "menu_generated", "estimated_total": 26000, "…": "…" },
  "days": [ { "id": "…", "day_date": "2026-12-10", "…": "…" } ],
  "snapshot": [
    { "ingredient_id": "…", "name": "bayam", "unit": "gram", "price": 20 }
  ]
}
```

`404 PREP_NOT_FOUND`. Served from `cache:{id}` when present; the snapshot is the price
freeze used for every estimate.

---

## Catalog

### `GET /api/v1/ingredients` — list ingredients

Response `200`: array of
`{ "id", "name", "category": "vegetable|protein|carb|spice|other", "unit": "piece|gram|ml", "available", "region" }`.
Seeded by migration `005_seed_ingredients.sql`.

### `POST /api/v1/ingredients` — insert an ingredient

```bash
curl -X POST localhost:3000/api/v1/ingredients \
  -H 'content-type: application/json' \
  -d '{"name":"bayam","category":"vegetable","unit":"gram","available":true,"region":"id"}'
```

Response `201`: the created `Ingredient` (server-generated UUID). `available` defaults to
`true`, `region` to `"id"`.

### `POST /api/v1/ingredients/{id}/prices` — append a price

```bash
curl -X POST localhost:3000/api/v1/ingredients/$INGREDIENT_ID/prices \
  -H 'content-type: application/json' \
  -d '{"price_per_unit_idr":25,"effective_from":"2026-12-09T00:00:00"}'
```

Response `201` (empty body). `effective_from` defaults to now. `400 INVALID_PRICE` for a
negative price; `404 INGREDIENT_NOT_FOUND` for an unknown id. Current price = latest by
`(effective_from, id)`.

The same operation from the CLI:

```bash
cargo run -p mealprep --bin admin -- add-price \
  --name bayam --price-idr 25 --effective-from 2026-12-09T00:00:00Z
```

### `GET /api/v1/recipes` — list recipes

Response `200`: array of `{ "id", "name", "description", "tags": [] }`. Seeded by
migration `006_seed_recipes.sql` (~20 Indonesian recipes).

---

## Health

### `GET /health/live`

`200` with plain-text `ok`. No dependency checks.

### `GET /health/ready`

`200` with `{"status":"ready"}` after `SELECT 1` succeeds; `500` otherwise. Redis is
not checked because the service runs correctly without it.

---

## Full flow (curl)

```bash
curl -s localhost:3000/health/live
PREP=$(curl -s -X POST localhost:3000/api/v1/meal-preps \
  -H 'content-type: application/json' \
  -d '{"owner":"smoke","week_start":"2026-12-10","budget_idr":70000}')
ID=$(echo "$PREP" | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
curl -s -X POST "localhost:3000/api/v1/meal-preps/$ID/menu/generate" | python3 -m json.tool
curl -s "localhost:3000/api/v1/meal-preps/$ID" | python3 -m json.tool
```

To submit, choose each of the seven day dates (from the generate response) via
`POST /api/v1/meal-preps/$ID/days/<date>/choose`, then `POST .../submit`.

## Schema reference

`MealPrep`, `MealPrepDay`, `MealPrepDetail`, `IngredientSnapshot`, `Ingredient`, `Recipe`,
`BudgetSuggestionResponse`, `ErrorEnvelope`, all enums and the `Idr` type are defined once
in `docs/openapi.yaml` under `components/schemas`. That file is the source of truth;
this page uses the same names.
