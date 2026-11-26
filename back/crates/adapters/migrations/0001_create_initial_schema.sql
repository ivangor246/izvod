CREATE SCHEMA IF NOT EXISTS izvod;

CREATE TABLE IF NOT EXISTS izvod.owner_credentials (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    password_hash text NOT NULL
);

CREATE TABLE IF NOT EXISTS izvod.owner_sessions (
    token_digest bytea PRIMARY KEY CHECK (octet_length(token_digest) = 32),
    expires_at timestamptz NOT NULL
);

CREATE TABLE IF NOT EXISTS izvod.channels (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    topic text NOT NULL CHECK (char_length(topic) BETWEEN 1 AND 2000)
);

ALTER TABLE izvod.channels
    ADD COLUMN IF NOT EXISTS post_language text NOT NULL DEFAULT 'English'
        CHECK (char_length(post_language) BETWEEN 1 AND 80),
    ADD COLUMN IF NOT EXISTS post_style text NOT NULL DEFAULT 'Clear and concise'
        CHECK (char_length(post_style) BETWEEN 1 AND 2000),
    ADD COLUMN IF NOT EXISTS post_max_characters integer NOT NULL DEFAULT 1500
        CHECK (post_max_characters BETWEEN 1 AND 4096),
    ADD COLUMN IF NOT EXISTS auto_publish boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS evidence_mode text NOT NULL DEFAULT 'primary_or_corroborated'
        CHECK (evidence_mode IN ('primary_or_corroborated', 'two_independent_sources', 'minimum_score')),
    ADD COLUMN IF NOT EXISTS minimum_evidence_score smallint
        CHECK (CASE WHEN evidence_mode = 'minimum_score'
            THEN minimum_evidence_score IS NOT NULL AND minimum_evidence_score BETWEEN 0 AND 100
            ELSE minimum_evidence_score IS NULL END);

CREATE TABLE IF NOT EXISTS izvod.rss_sources (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    channel_id integer NOT NULL REFERENCES izvod.channels ON DELETE CASCADE,
    url text NOT NULL CHECK (octet_length(url) BETWEEN 1 AND 2048),
    UNIQUE (channel_id, url)
);
