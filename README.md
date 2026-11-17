# Izvod

Izvod (Извод) is an open-source, self-hosted tool for turning source material into Telegram posts with AI.

The first release will collect material from RSS and web search, group coverage of the same event, and assess the
available evidence. It will draft posts with source links and let the owner review them or enable scheduled publishing
for each channel. The web dashboard will support English and Russian, with light and dark themes.

The project is at the Rust workspace stage. See [Architecture](docs/architecture.md) for the first release design.

## Development

Install Rust through `rustup` and use `make help` to list the available commands. See
[Development](docs/development.md) for the build and check workflow.

## License

You may use Izvod under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE).
