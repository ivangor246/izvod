# Izvod

Izvod (Извод) is an open-source, self-hosted tool for turning source material into Telegram posts with AI.

The first release will collect material from RSS and web search, group coverage of the same event, and assess the
available evidence. It will draft posts with source links and let the owner review them or enable scheduled publishing
for each channel. The web dashboard will support English and Russian, with light and dark themes.

The HTTP server and PostgreSQL setup are ready. See [Architecture](docs/architecture.md) for the first release design.

## Run locally

With Docker Compose and Make installed, copy `.env.example` to `.env` and set `POSTGRES_PASSWORD`.
Run `make up`, then open `http://localhost:3000/ready` to check the database connection.
Use `make logs` to see recent logs and `make down` to stop the stack while keeping its data.

## Development

Install Rust through `rustup` and use `make help` to list the available commands. See
[Backend development](back/docs/development.md) for build, test, and server configuration details.

## License

You may use Izvod under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE).
