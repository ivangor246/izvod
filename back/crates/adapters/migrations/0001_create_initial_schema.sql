CREATE SCHEMA IF NOT EXISTS izvod;

CREATE TABLE IF NOT EXISTS izvod.owner_credentials (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    password_hash text NOT NULL
);

CREATE TABLE IF NOT EXISTS izvod.owner_sessions (
    token_digest bytea PRIMARY KEY CHECK (octet_length(token_digest) = 32),
    expires_at timestamptz NOT NULL
);
