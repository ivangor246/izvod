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

Use the root `Makefile` as the primary interface for development and Docker Compose operations once it is available.
Document workflows using the corresponding Make target as it is added.

After significant changes, run `make check` once the target exists, plus any integration or browser checks relevant to
the change. Use real PostgreSQL for persistence integration tests and controlled HTTP fixtures for external providers.
