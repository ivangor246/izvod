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
