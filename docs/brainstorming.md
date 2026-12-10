# Brainstorming — MealPrep Learning Workspace

Date: 2026-12-09

This is the decision record from the design conversation. The full design lives in
`docs/superpowers/specs/2026-12-09-mealprep-learning-workspace-design.md`; this file keeps the
questions, the answers and the diagrams.

## Questions asked, and what came back

1. **What are we building?** A meal-prep planner from `docs/context.md`: initiate a week,
   generate an Indonesian menu from available ingredients and a budget, choose day by day,
   submit, then query the result.
2. **Rust or Go?** Rust. The Go implementation described in the notes is prior art only;
   this repo is the Rust continuation, with its own database and migrations (no shared Go DB).
3. **One service or many?** One service now (`mealprep`), laid out so the next service is a
   new workspace member rather than a restructure.
4. **How do we cover the whole roadmap video?** Two-part workspace: the real service covers
   the backend half, and `labs/rust-fundamentals` covers the beginner half with 13 runnable lessons.
5. **Money?** Integer IDR (`Idr` newtype), never floats; estimates rounded to the nearest 1,000.
6. **Auth?** None in v1. `owner` is a string supplied at creation.
7. **SQLx checked at compile time?** No: runtime-checked `query_as` keeps `cargo check`
   working without a live database.
8. **Cache what?** Only `GET /meal-preps/{id}` detail, with a TTL; mutations invalidate it.
9. **Budget suggestion in v1?** Yes: average of the owner's last five submitted totals,
   rounded to 1,000.
10. **What happens on repeat actions?** Repeat submit is 409; repeat generate returns the
    existing menu (200). Budget edits recompute but never re-run generation.

## Decisions

- **Rust, not Go.** The Go project is prior art with a separate DB and migrations.
- **Two-part workspace.** Shared kernel crates (`config`, `errors`, `telemetry`, `domain`),
  one Axum service (`mealprep`), one lab crate (`rust-fundamentals`).
- **One service now.** The other story services are future work, listed in `system-design.md`.
- **Builder-check resolutions** (see the spec): budget changes do not regenerate; repeat
  submit is 409; second generate is a no-op returning the menu; only detail is cached;
  quantities and prices are integers; budget suggestion is read-only.
- **Budget suggestion is in v1**, as a suggestion only: the caller still supplies the budget.

## Workspace shape

```mermaid
flowchart LR
    subgraph shared["crates/ (shared kernel)"]
        config[common-config]
        errors[common-errors]
        telemetry[common-telemetry]
        domain[mealprep-domain]
    end
    subgraph services["services/"]
        mealprep[mealprep + admin]
    end
    subgraph labs["labs/"]
        fundamentals[rust-fundamentals]
    end
    mealprep --> config
    mealprep --> errors
    mealprep --> telemetry
    mealprep --> domain
```

## The flow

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
    G->>G: score candidates (JoinSet + Semaphore, Arc<Mutex>)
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

## Deferred / not in v1

- Auth, users, frontend.
- Regenerate endpoint, splitting the domain into several network services.
- Caching list responses (arbitrary filter cache keys).
- Shopping-list, catalog, scheduler and analytics services (candidates in `system-design.md`).
