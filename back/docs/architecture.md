# Backend architecture

## Rust workspace

| Crate | Responsibility |
| --- | --- |
| `domain` | Editorial types, state transitions, and publication rules. |
| `application` | Use cases and the interfaces they need for storage and external services. |
| `adapters` | PostgreSQL, document fetching, RSS, search, AI, and publishing implementations. |
| `server` | HTTP, owner commands, worker lifecycle, and dependency wiring. |

The application depends on the domain. Adapters implement application interfaces, and the server wires them together.
Keep provider types inside their adapters so a new search engine or publisher leaves editorial rules intact.

Brave Search is the first search adapter. The `genai` adapter connects to OpenAI, Claude, DeepSeek, Alice AI through
Yandex AI Studio, and Ollama. One provider and model selection applies to all channels. The owner can change it
independently of the stored integration keys.
The Telegram adapter verifies the bot and its posting rights before linking a channel.
Each link stores the stable Telegram chat ID and the bot ID used for verification.

## Rust module layout

Keep a single-file module in `name.rs`. When it gains a child module in a separate file, move `name.rs` to
`name/mod.rs` and keep the child modules in that directory. For example, `http/channels/mod.rs` declares
`publication`, which lives in `http/channels/publication.rs`.

## Editorial workflow

Collect RSS entries, web search results, and owner-submitted article links. Deduplicate by URL within each channel
and assess relevance, timeliness, and reader interest. Group reports of the same event within their channel so a shared
story can still appear in another channel.

The RSS adapter parses RSS and Atom documents using the final feed URL to resolve relative links. It keeps entries
with an HTTP(S) article link and a title or body. RSS 2.0 entries can use a GUID as their article URL when the item
has no usable link and the GUID is a permalink. Inline text or HTML takes precedence over the summary. The adapter
preserves source markup, citation fragments, and the publication date when supplied.

Each material keeps its last saved assessment of relevance, timeliness, and reader interest. The assessment records
the channel topic, provider, model, and time used for that request. These ratings guide editorial selection.
Channels can opt into background assessment. Each server leases one unassessed material at a time in PostgreSQL.
The model call runs outside the database transaction. A background result can only fill an empty assessment
under its original, unexpired lease. A manual result saved during that call takes precedence.
The evidence policy separately evaluates corroboration and contradictions before publication.

Event grouping compares what happened, to whom, where, and when. The owner can preview groups for a batch of
reports within one channel. Reports about separate occurrences can share a subject. The model is asked to keep
uncertain matches separate. The application checks that every selected material appears exactly once.

The owner can save reviewed groups as channel events. Each material belongs to at most one event in its own channel.
Saving a batch is atomic. Repeating the same grouping reuses the event IDs. Source URLs stay with the materials.

An incoming article can join an existing event by owner choice or model comparison with archived and recent reports.
The server groups the incoming article and one representative per candidate in one model call. Only its own group
determines the assignment. Membership writes serialize per channel and recheck the candidates after inference.

Channels can opt into automatic classification independently of assessment. The worker selects unassigned
materials assessed against the current topic with at least medium relevance, timeliness, and interest.
A match against multiple current events puts the material in the channel's classification review queue. Manual and
background comparisons recheck the candidate set under the channel lock and save the matching IDs with the review
flag. The owner sees the matches used in that decision even if the candidate window changes. The worker
checks its lease, channel settings, and membership before saving. A new assessment invalidates an in-flight comparison.

Within a channel, RSS collection identifies a material by its exact normalized article URL, including query and
fragment. It keeps the first collected version and records each contributing feed URL. Removing a subscription
preserves these records. Collecting the same URL in another channel creates a separate material.

Web search collection uses the same channel and URL identity as RSS. The result URL identifies the article across
redirects. Search contributes the title and the downloaded page supplies the body. A later RSS match adds its feed
to the material's sources while preserving the first collected version.

Each server collects one due RSS subscription at a time using the same workflow as manual collection.
PostgreSQL leases the subscription for one minute. The worker releases the database connection during download
and limits the collection attempt to 45 seconds. An interrupted lease expires so another worker can retry.
Workers poll every five seconds when idle and take the next due feed immediately after finishing one.

Web search has a separate per-channel interval because searches use the deployment's Brave account.
Each server runs one search at a time alongside the RSS worker. A search and its sequential article downloads
have a six-minute timeout and a seven-minute database lease. After an interruption another worker can reclaim
the channel and skip articles already saved.

Each channel sets its topic, sources, post language, style, length, and evidence policy. By default, the policy accepts
a primary source or corroboration from two independent sources. The owner can require two independent sources or use
a minimum score from the model. A configured authoritative source can satisfy the policy on its own. Material
contradictions always require owner review. Store supporting sources and assessment reasons with each draft. Take
citation links from the collected evidence.

An event evidence check compares a central claim against collected articles. The model classifies each excerpt
and identifies shared reporting origins. The application validates the material IDs, supplies the stored citation URLs,
and evaluates the channel policy. It retains the report when the event grows. Only full membership coverage can
satisfy the policy. The owner designates authoritative RSS subscriptions per channel.
Collection records whether a feed ever supplied the stored version of each article. Evaluation uses current
subscriptions and these recorded matches, including when the owner reads an existing report.

Corroboration requires two known, distinct reporting origins. Syndicated copies share the original report's origin.
Score thresholds use whole percentages from 0 to 100, inclusive. Meeting a score threshold requires a model score
and at least one supporting source.

Each generated draft is an immutable event revision. Its evidence snapshot retains the checked claim, assessment
reason, material roles, and policy result at generation time. The server appends source URLs and counts them toward
the channel's text limit. A later evidence check or format change leaves previous revisions available for review.

Channel opt-in enables background preparation through the first draft. Each event leases one model call at a time.
The report records how many materials belonged to the event when checked, including those outside the model sample.
New membership triggers a fresh check before drafting. Report and draft writes validate the lease under the channel
lock and use the same membership, format, evidence, and version checks as the owner API. Manual reports invalidate
an outstanding lease. Any saved draft ends background preparation for the event.

Owner review is the default. An edit creates a pending revision with its original evidence and source links.
Only the latest revision accepts review decisions. Approval requires the reviewed evidence and format to be current.
Historical decisions remain attached to the corresponding versions.
Weekly publication slots use the channel's local time. PostgreSQL checks the current minute and locks one due
channel at a time. The worker selects the oldest eligible event by ID, skipping superseded or stale drafts.
An explicit approval qualifies a current revision. A pending revision requires channel opt-in and accepted evidence.
Rejection excludes the revision. Collection schedules operate independently.

## Persistence

PostgreSQL stores content, settings, owner sessions, and background jobs. Job leases allow interrupted work to resume.
Both publication paths reserve the selected revision and its linked chat under the channel lock.
A manual send verifies the chat and bot IDs shown to the owner.
A partial unique index allows one queued, unconfirmed, or sent attempt per channel event. Scheduled attempts also have
a unique channel and local minute, including after a failed send or a daylight saving clock change.
The worker records empty checks so other servers can take the next channel.
A separate dispatcher claims one queued attempt at a time. Under the channel lock it rechecks the destination,
weekly slot and eligibility of that revision. It marks stale attempts as not sent and eligible attempts as unconfirmed
before contacting Telegram.
Before sending, the adapter checks that the current token belongs to the linked bot.

The server locks only the attempt row during the Telegram send. This excludes manual resolution while the request
is in flight. A matching receipt records the message ID. A definite refusal releases the event for another attempt.
An interruption or ambiguous response leaves the durable reservation for the owner to reconcile with the channel.

Integration credentials belong to the deployment and are shared across channels. The server encrypts each value
with AES-256-GCM using a separate master key. The integration identifier is authenticated as associated data.
PostgreSQL stores the ciphertext, authentication tag, and randomly generated nonce together.
