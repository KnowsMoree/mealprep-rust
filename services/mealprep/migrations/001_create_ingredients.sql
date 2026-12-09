CREATE TABLE ingredients (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    category TEXT NOT NULL CHECK (category IN ('vegetable', 'protein', 'carb', 'spice', 'other')),
    unit TEXT NOT NULL CHECK (unit IN ('piece', 'gram', 'ml')),
    available BOOLEAN NOT NULL,
    region TEXT NOT NULL
);
