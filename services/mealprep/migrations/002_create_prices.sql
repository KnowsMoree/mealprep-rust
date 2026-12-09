CREATE TABLE ingredient_prices (
    id UUID PRIMARY KEY,
    ingredient_id UUID NOT NULL REFERENCES ingredients (id) ON DELETE CASCADE,
    price_per_unit_idr BIGINT NOT NULL CHECK (price_per_unit_idr >= 0),
    effective_from TIMESTAMPTZ NOT NULL
);

CREATE INDEX ingredient_prices_current_idx
    ON ingredient_prices (ingredient_id, effective_from DESC, id DESC);
