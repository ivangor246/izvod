CREATE SCHEMA IF NOT EXISTS izvod;

CREATE TABLE IF NOT EXISTS izvod.owner_credentials (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    password_hash text NOT NULL
);
