# Architecture

These decisions guide the first release.

`back/` owns the server and `front/` owns the dashboard. The root holds shared development commands,
Docker Compose configuration, and project documentation.

Use a modular monolith. One Rust process serves the dashboard and the JSON API at `/api/v1` and runs background workers.
The dashboard uses the same origin as the API. Docker Compose runs the application and PostgreSQL. A single owner can
manage multiple Telegram channels with separate settings. Public deployments use an HTTPS reverse proxy.

See [Backend architecture](../back/docs/architecture.md) for the editorial workflow, integrations, and persistence.
See [Frontend architecture](../front/docs/architecture.md) for the dashboard stack, language, and theme.
