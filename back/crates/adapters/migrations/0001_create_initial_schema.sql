CREATE SCHEMA IF NOT EXISTS izvod;

CREATE TABLE IF NOT EXISTS izvod.integration_credentials (
    integration text PRIMARY KEY,
    ciphertext bytea NOT NULL
);

CREATE TABLE IF NOT EXISTS izvod.model_settings (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    provider text NOT NULL CHECK (provider IN ('openai', 'anthropic', 'deepseek', 'yandex', 'ollama')),
    model text NOT NULL CHECK (btrim(model) <> '')
);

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
    ADD COLUMN IF NOT EXISTS collection_interval_minutes bigint
        CHECK (collection_interval_minutes BETWEEN 1 AND 4294967295),
    ADD COLUMN IF NOT EXISTS search_interval_minutes bigint
        CHECK (search_interval_minutes BETWEEN 1 AND 4294967295),
    ADD COLUMN IF NOT EXISTS search_last_attempt_at timestamptz,
    ADD COLUMN IF NOT EXISTS search_lease_until timestamptz,
    ADD COLUMN IF NOT EXISTS telegram_destination jsonb CHECK (jsonb_typeof(telegram_destination) = 'object'),
    ADD COLUMN IF NOT EXISTS auto_classify boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS auto_assess boolean NOT NULL DEFAULT false,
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

ALTER TABLE izvod.rss_sources
    ADD COLUMN IF NOT EXISTS authoritative boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS last_attempt_at timestamptz,
    ADD COLUMN IF NOT EXISTS lease_until timestamptz;

CREATE TABLE IF NOT EXISTS izvod.materials (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    channel_id integer NOT NULL REFERENCES izvod.channels ON DELETE CASCADE,
    article_url text NOT NULL,
    url_digest bytea NOT NULL CHECK (url_digest = sha256(convert_to(article_url, 'UTF8'))),
    title text,
    body text,
    published_at timestamptz,
    collected_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (channel_id, url_digest)
);

ALTER TABLE izvod.materials
    ADD COLUMN IF NOT EXISTS assessment jsonb CHECK (jsonb_typeof(assessment) = 'object'),
    ADD COLUMN IF NOT EXISTS classification_review_required boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS matching_event_ids bigint[] NOT NULL DEFAULT '{}',
    ADD COLUMN IF NOT EXISTS classification_available_at timestamptz,
    ADD COLUMN IF NOT EXISTS assessment_available_at timestamptz;

-- Merging two suggested events can leave a single candidate for owner review.
DO $migration$
DECLARE
    old_check name;
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'izvod.materials'::regclass
                   AND conname = 'matching_events_require_review') THEN
        SELECT conname INTO old_check FROM pg_constraint WHERE conrelid = 'izvod.materials'::regclass
            AND contype = 'c' AND pg_get_constraintdef(oid) LIKE '%cardinality(matching_event_ids)%';
        IF old_check IS NOT NULL THEN
            EXECUTE format('ALTER TABLE izvod.materials DROP CONSTRAINT %I', old_check);
        END IF;
        ALTER TABLE izvod.materials ADD CONSTRAINT matching_events_require_review
            CHECK (classification_review_required OR cardinality(matching_event_ids) = 0);
    END IF;
END
$migration$;

CREATE INDEX IF NOT EXISTS pending_material_assessments ON izvod.materials (channel_id, id)
    WHERE assessment IS NULL;

CREATE TABLE IF NOT EXISTS izvod.material_feeds (
    material_id bigint NOT NULL REFERENCES izvod.materials ON DELETE CASCADE,
    feed_url text NOT NULL,
    PRIMARY KEY (material_id, feed_url)
);

ALTER TABLE izvod.material_feeds
    ADD COLUMN IF NOT EXISTS matches_saved_content boolean NOT NULL DEFAULT false;

CREATE TABLE IF NOT EXISTS izvod.events (
    channel_id integer NOT NULL REFERENCES izvod.channels ON DELETE CASCADE,
    id bigint GENERATED ALWAYS AS IDENTITY,
    PRIMARY KEY (channel_id, id)
);

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_attribute WHERE attrelid = 'izvod.materials'::regclass
            AND attname = 'event_id' AND NOT attisdropped
    ) THEN
        ALTER TABLE izvod.materials
            ADD COLUMN event_id bigint,
            ADD FOREIGN KEY (channel_id, event_id) REFERENCES izvod.events (channel_id, id);
    END IF;
END
$migration$;

CREATE INDEX IF NOT EXISTS materials_by_event ON izvod.materials (channel_id, event_id, id)
    WHERE event_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS pending_material_classifications ON izvod.materials (channel_id, id)
    WHERE event_id IS NULL AND assessment IS NOT NULL AND NOT classification_review_required;

ALTER TABLE izvod.events
    ADD COLUMN IF NOT EXISTS evidence jsonb CHECK (jsonb_typeof(evidence) = 'object');

CREATE TABLE IF NOT EXISTS izvod.event_drafts (
    channel_id integer NOT NULL,
    event_id bigint NOT NULL,
    version bigint NOT NULL CHECK (version > 0),
    content jsonb NOT NULL CHECK (jsonb_typeof(content) = 'object'),
    PRIMARY KEY (channel_id, event_id, version),
    FOREIGN KEY (channel_id, event_id) REFERENCES izvod.events (channel_id, id) ON DELETE CASCADE
);

ALTER TABLE izvod.event_drafts
    ADD COLUMN IF NOT EXISTS owner_approved boolean;

CREATE TABLE IF NOT EXISTS izvod.telegram_deliveries (
    attempt_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    channel_id integer NOT NULL,
    event_id bigint NOT NULL,
    version bigint NOT NULL,
    chat_id bigint NOT NULL CHECK (chat_id < 0),
    bot_id bigint NOT NULL CHECK (bot_id > 0),
    state text NOT NULL DEFAULT 'unconfirmed',
    message_id bigint CHECK (message_id > 0),
    CHECK ((state = 'sent') = (message_id IS NOT NULL)),
    FOREIGN KEY (channel_id, event_id, version) REFERENCES izvod.event_drafts ON DELETE CASCADE
);

ALTER TABLE izvod.telegram_deliveries
    DROP CONSTRAINT IF EXISTS telegram_deliveries_state_check,
    ADD CONSTRAINT telegram_deliveries_state_check CHECK (state IN ('queued', 'unconfirmed', 'sent', 'not_sent'));

CREATE INDEX IF NOT EXISTS queued_telegram_deliveries ON izvod.telegram_deliveries (attempt_id) WHERE state = 'queued';

CREATE UNIQUE INDEX IF NOT EXISTS active_telegram_delivery ON izvod.telegram_deliveries (channel_id, event_id)
    WHERE state <> 'not_sent';

CREATE INDEX IF NOT EXISTS telegram_delivery_history ON izvod.telegram_deliveries (channel_id, event_id, attempt_id);

ALTER TABLE izvod.channels
    ADD COLUMN IF NOT EXISTS publication_time_zone text NOT NULL DEFAULT 'UTC',
    ADD COLUMN IF NOT EXISTS publication_slots jsonb NOT NULL DEFAULT '[]'
        CHECK (jsonb_typeof(publication_slots) = 'array'),
    ADD COLUMN IF NOT EXISTS publication_checked_at timestamptz;

CREATE INDEX IF NOT EXISTS scheduled_channels ON izvod.channels (id)
    WHERE publication_slots <> '[]'::jsonb AND telegram_destination IS NOT NULL;

ALTER TABLE izvod.telegram_deliveries
    ADD COLUMN IF NOT EXISTS scheduled_local_minute timestamp;

CREATE UNIQUE INDEX IF NOT EXISTS one_delivery_per_slot
    ON izvod.telegram_deliveries (channel_id, scheduled_local_minute)
    WHERE scheduled_local_minute IS NOT NULL;

ALTER TABLE izvod.channels
    ADD COLUMN IF NOT EXISTS auto_prepare boolean NOT NULL DEFAULT false;

ALTER TABLE izvod.events
    ADD COLUMN IF NOT EXISTS preparation_available_at timestamptz,
    ADD COLUMN IF NOT EXISTS evidence_material_count bigint CHECK (evidence_material_count > 0);

ALTER TABLE izvod.events ADD COLUMN IF NOT EXISTS merged_into bigint;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'izvod.events'::regclass
                   AND conname = 'merged_event_target') THEN
        ALTER TABLE izvod.events ADD CONSTRAINT merged_event_target
            FOREIGN KEY (channel_id, merged_into) REFERENCES izvod.events (channel_id, id);
    END IF;
END
$migration$;

CREATE INDEX IF NOT EXISTS active_event_ids ON izvod.events (channel_id, id DESC) WHERE merged_into IS NULL;

CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE EXTENSION IF NOT EXISTS btree_gist;

-- Imported HTML often has no separate title. Prefer its heading to the surrounding site markup.
CREATE OR REPLACE FUNCTION izvod.story_heading(title text, body text) RETURNS text
LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT left(coalesce(nullif(btrim(title), ''),
        nullif(btrim(substring(left(body, 16384) FROM '(?is)<title(?:\s[^>]*)?>([^<]+)</title>')), ''),
        btrim(regexp_replace(left(body, 2048), '<[^>]*>', ' ', 'g')), ''), 384)
$$;

CREATE INDEX IF NOT EXISTS assigned_story_headings ON izvod.materials USING gist
    (channel_id, izvod.story_heading(title, body) gist_trgm_ops) WHERE event_id IS NOT NULL;
