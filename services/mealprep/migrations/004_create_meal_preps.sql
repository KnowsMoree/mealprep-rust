CREATE TABLE meal_preps (
    id UUID PRIMARY KEY,
    owner TEXT NOT NULL,
    week_start DATE NOT NULL,
    budget_idr BIGINT NULL CHECK (budget_idr >= 0),
    status TEXT NOT NULL CHECK (status IN ('draft', 'menu_generated', 'submitted')),
    estimated_total_idr BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL,
    submitted_at TIMESTAMPTZ NULL
);

CREATE TABLE meal_prep_ingredients (
    meal_prep_id UUID NOT NULL REFERENCES meal_preps (id) ON DELETE CASCADE,
    ingredient_id UUID NOT NULL,
    name_snapshot TEXT NOT NULL,
    unit_snapshot TEXT NOT NULL,
    price_snapshot_idr BIGINT NOT NULL,
    PRIMARY KEY (meal_prep_id, ingredient_id)
);

CREATE TABLE meal_prep_days (
    id UUID PRIMARY KEY,
    meal_prep_id UUID NOT NULL REFERENCES meal_preps (id) ON DELETE CASCADE,
    day_date DATE NOT NULL,
    recipe_id UUID NULL REFERENCES recipes (id),
    status TEXT NOT NULL CHECK (status IN ('proposed', 'chosen')),
    estimated_cost_idr BIGINT NOT NULL,
    over_budget BOOLEAN NOT NULL,
    chosen_at TIMESTAMPTZ NULL,
    UNIQUE (meal_prep_id, day_date)
);

CREATE INDEX meal_preps_owner_week_idx ON meal_preps (owner, week_start DESC);
CREATE INDEX meal_preps_submitted_idx ON meal_preps (owner, submitted_at DESC)
    WHERE submitted_at IS NOT NULL;
