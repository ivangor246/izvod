# Development

## Conventions

- Write documentation, code comments, and commit messages in English. Keep documentation and comments concise.
- Limit lines in code and documentation to 120 characters.
- Use a single line for each Conventional Commits message, for example `feat: add web search`.
- Keep the README focused on what the project does and how to use what is available. Record design decisions in
  [Architecture](architecture.md). Update the relevant document when behavior changes.
- When introducing or updating dependencies, tools, or container images, check the current stable releases for
  compatibility. Pin toolchain and image versions and commit the dependency lockfiles.

## Commands and checks

Use the root [Makefile](../Makefile) as the primary interface. Run `make build` to build the workspace and
`make format` to format Rust code. `make help` lists all commands. The first Rust command can download the pinned
toolchain and components through `rustup`.

After significant changes, run `make check` for formatting, Clippy, and tests, plus any integration or browser checks
relevant to the change. Use real PostgreSQL for persistence integration tests and controlled HTTP fixtures for external
providers.

Run `make test-integration` to check startup, migrations, health and readiness during a database outage, and shutdown.
The test creates its own Compose project with a temporary host port and removes it with its image and volume on exit.

## Runtime and migrations

Set `POSTGRES_PASSWORD` in `.env` or the environment used to run Compose. `POSTGRES_DB` and `POSTGRES_USER` are
optional and default to `izvod`. PostgreSQL uses these settings when initializing an empty data volume. Changing them
later does not rename the existing database, change its user, or reset its password.

Compose publishes the server on the host's loopback address. Set `IZVOD_PORT` in `.env` or the environment to change
the host port. Inside the app container, the HTTP port is fixed. Set `RUST_LOG` to adjust logging.
`GET /health` returns `200` while the server is running. `GET /ready` returns `200` when PostgreSQL responds
and `503` when it does not.

The server applies embedded SQLx migrations before it starts accepting requests. Use `make migrate` to run the same
migrations without starting the HTTP server. Add new numbered migrations under `crates/adapters/migrations/`, use the
`izvod` schema for application tables, and preserve migrations that have already been applied.

Compose passes database connection settings to the app as `PG_HOST`, `PG_DB`, `PG_USER`, and `PG_PASS`.
When starting the server outside Compose, set `IZVOD_BIND_ADDR` to the listen address and port. The app also reads
standard PostgreSQL variables such as `PGHOST`, `PGPORT`, `PGDATABASE`, `PGUSER`, and `PGPASSWORD`. The app-specific
variables take precedence when set.
