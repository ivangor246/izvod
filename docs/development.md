# Development

## Conventions

- Write documentation, code comments, and commit messages in English. Keep documentation and comments concise.
- Limit lines in code and documentation to 120 characters.
- Use a single line for each Conventional Commits message, for example `feat: add web search`.
- Keep the README focused on what the project does and how to use it. Record design decisions in the relevant
  [architecture document](architecture.md) and update it as behavior changes.
- When introducing or updating dependencies, tools, or container images, check the current stable releases for
  compatibility. Pin toolchain and image versions and commit the dependency lockfiles.

## Commands and checks

Run commands from the repository root through the [Makefile](../Makefile). `make help` lists the available targets.
After significant changes, run `make check` and any integration or browser checks relevant to the change.

See [Backend development](../back/docs/development.md) for Rust commands, integration tests, and server configuration.
