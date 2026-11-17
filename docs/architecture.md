# Architecture

These decisions describe the first release and guide implementation.

## Application structure

Use a modular monolith. One Rust process serves the React and Tailwind CSS dashboard, the versioned JSON API, and
background workers. Docker Compose runs the application and PostgreSQL. This gives a single owner a small deployment
while supporting separate settings for each Telegram channel.

| Rust crate | Responsibility |
| --- | --- |
| `domain` | Editorial types, state transitions, and publication rules. |
| `application` | Use cases and the interfaces they need for storage and external services. |
| `adapters` | PostgreSQL, document fetching, RSS, search, AI, and publishing implementations. |
| `server` | HTTP, owner commands, worker lifecycle, and dependency wiring. |

Dependencies point inward. The domain is independent of infrastructure. The application depends on the domain, adapters
implement application interfaces, and the server wires them together. Keep provider types inside their adapters so that
adding a search engine or publisher leaves editorial rules intact.

Brave Search is the first search adapter. The `genai` adapter connects to OpenAI, Claude, DeepSeek, Alice AI through
Yandex AI Studio, and Ollama. The owner chooses the model in the dashboard. The Telegram adapter delivers a single text
post with source links.

## Editorial workflow

Collect and normalize RSS entries and web results, remove exact duplicates, and assess relevance, timeliness, and
reader interest. Group reports of the same event. Deduplicate events within each channel so a shared story can still
appear in another channel.

Each channel sets its topic, sources, post language, style, length, and evidence policy. By default, the policy accepts
a primary source or corroboration from two independent sources. The owner can require two independent sources or use
a minimum score from the model. A configured authoritative source can satisfy the policy on its own. Material
contradictions always require owner review. Store supporting sources and assessment reasons with each draft. Take
citation links from the collected evidence.

Owner review is the default. Approval applies to a specific draft version. Each channel can opt into automatic
publishing for drafts that meet its evidence policy. Collection runs on its own interval. Scheduled delivery uses
weekday and time slots in the channel's time zone, with at most one post per slot. Missed slots are skipped.

## Persistence and operation

PostgreSQL stores content, settings, sessions, and background jobs. Job leases allow interrupted work to resume.
Record a successful send with the remote message ID. An ambiguous Telegram send requires owner resolution before
another attempt because retrying could create a duplicate post.

The dashboard uses a session for the single owner. Integration credentials are encrypted before storage with a master
key supplied separately to the application. Public deployments use an HTTPS reverse proxy.
