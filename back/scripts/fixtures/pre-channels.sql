-- Schema and SQLx history from Izvod commit 6ba1f4f.
CREATE SCHEMA izvod;

CREATE TABLE izvod.owner_credentials (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    password_hash text NOT NULL
);

CREATE TABLE izvod.owner_sessions (
    token_digest bytea PRIMARY KEY CHECK (octet_length(token_digest) = 32),
    expires_at timestamptz NOT NULL
);

CREATE TABLE public._izvod_migrations (
    version bigint PRIMARY KEY,
    description text NOT NULL,
    installed_on timestamptz NOT NULL DEFAULT now(),
    success boolean NOT NULL,
    checksum bytea NOT NULL,
    execution_time bigint NOT NULL
);

INSERT INTO public._izvod_migrations (version, description, success, checksum, execution_time)
VALUES (1, 'create initial schema', true,
        decode('a3d05135c2a0010b7d35dda0b79b33b0b094b2b7a906840be88d199207b5094d1b6fb78bcfd69ba8c7eaf540ab1926c7',
               'hex'),
        0);

INSERT INTO izvod.owner_credentials (password_hash) VALUES (:'owner_password_hash');
INSERT INTO izvod.owner_sessions (token_digest, expires_at)
VALUES (sha256(decode(:'session_token', 'hex')), now() + INTERVAL '1 day');
