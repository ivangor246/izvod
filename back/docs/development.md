# Backend development

## Build and checks

Run `make build` to build the Rust workspace and `make format` to format it. Run Cargo directly from `back/` to use
the pinned toolchain. The first Rust command can download the toolchain and components through `rustup`.

Use real PostgreSQL for persistence integration tests and controlled HTTP fixtures for external providers.
Run `make test-integration` with Rust, Docker, `curl`, and Python 3 installed. It checks host access, the owner and
channel APIs, concurrent RSS collection, recovery after a database outage, graceful shutdown during startup, and
upgrades from an earlier database schema and role. It also exercises the [first draft](first-draft.md) workflow
against PostgreSQL with fixture article content and model replies. It removes its test stacks on exit.

On pushes to `main`, [backend CI](../../.github/workflows/backend.yml) checks line length and runs `make check`,
`make build`, and `make test-integration`.

## Owner password

Run `make set-owner-password` to set or replace the owner password. The command prompts twice without echoing the
input. It also accepts one line from standard input for automation. Passwords must have 15 to 128 characters.
The command applies migrations and stores a salted Argon2id hash in PostgreSQL.

## Owner sessions

`POST /api/v1/auth/session` accepts a JSON object with a `password` field and sets a secure session cookie on `204`.
The login returns `401` for invalid credentials and `429` when attempts come in too quickly.
`GET /api/v1/auth/session` returns `204` for a valid session or `401` otherwise.
`DELETE /api/v1/auth/session` revokes the current session and clears the cookie.

Sessions last 24 hours and changing the owner password revokes them all. Use HTTPS for the dashboard, or `localhost`
for local development in browsers that allow secure cookies there.

## Integration credentials

To store integration keys, generate a master key once with `openssl rand -hex 32`. Set `IZVOD_MASTER_KEY`
in the app environment or Compose `.env` and run `make up`. Keep a separate backup of the master key for database
restores. Replacing it requires re-entering the saved credentials. RSS works with the variable unset.

Owner sessions can manage one key per integration at `/api/v1/integrations/{integration}/credential`.
Use `brave-search` for Brave Search, `openai` for OpenAI, `anthropic` for Claude, `deepseek` for DeepSeek,
`yandex` for Yandex AI Studio, and `telegram` for the Telegram bot token. Each key is shared across channels.

- `PUT` accepts `{"api_key":"..."}` and returns `204` after saving or replacing the key. Use a nonempty token
  containing printable ASCII characters without spaces. The request body limit is 8 KiB.
- `GET` returns `{"configured":true}` if a saved key can be decrypted or `{"configured":false}` if none is stored.
  This checks local storage. Saving or checking a key makes no request to the provider.
- `DELETE` removes the credential and returns `204`, including when it was already absent.

These endpoints return `503` when the master key is unset. A malformed master key prevents server startup.

## Model selection

Owner sessions can manage the deployment-wide model at `/api/v1/settings/model`.
`PUT` accepts a JSON object with `provider` and `model` and returns the saved selection.
Use `openai`, `anthropic`, `deepseek`, `yandex`, or `ollama` and the model identifier used by that provider.
The server trims surrounding spaces. An empty identifier, a control character, or an unknown provider returns `422`.

`GET` returns the saved object or `null` when no model is selected. `DELETE` clears the selection and returns `204`.
Selection works before credentials are configured. Saving a model makes no provider request.

An owner can call `POST /api/v1/settings/model/test` with an empty body to send a short prompt to the selected model.
The cloud probe can consume provider quota and limits output to 256 tokens. A complete, nonempty reply returns `204`.
No selection returns `409`, a missing key returns `503`, and a failed provider request or empty reply returns `502`.

All model calls share a 300-second inference timeout by default. Set `IZVOD_MODEL_TIMEOUT_SECONDS` to a positive
whole number in `.env` and run `make up` to change it, for example when using a slower local model. Expiration
returns `504`. If deploying behind a reverse proxy, allow extra response time for database reads and writes.
Background assessment, classification, and preparation use the same inference timeout plus 30 seconds for
processing. Their database leases allow a further 30 seconds for storing the result.

Yandex expects a model URI such as `gpt://<folder>/<model>/latest`. An invalid URI returns `422` during the probe.

Izvod requests direct answers from Ollama and enables JSON mode for assessment, grouping, and evidence checks.
Ollama keeps the generation token limit configured in the model. Reasoning models may need a longer inference timeout.
The server rejects truncated replies, including partial draft text.
Ollama uses no integration key. Set `IZVOD_OLLAMA_URL` to a base URL reachable from the server.
The default is `http://localhost:11434` outside Compose and `http://host.docker.internal:11434` inside Compose.
On Linux, a host Ollama instance must listen on an address reachable from the Docker network.

## Channels

`GET /api/v1/channels` lists channels by ID. `POST /api/v1/channels` creates a channel and returns it with `201`.
`GET /api/v1/channels/{id}` returns a channel. `PUT /api/v1/channels/{id}` replaces its settings and returns it.
Both requests by ID return `404` for a missing channel. All channel endpoints require an owner session.
Each channel has an `id`, `name`, and `topic`. Create and update requests take a JSON object with `name`
(1–120 characters) and `topic` (1–2,000 characters).
The server trims surrounding whitespace. Invalid settings, including NUL characters, return `422`.

`GET /api/v1/channels/{id}/publication-settings` returns the post settings. `PUT` on that path replaces them.
Both requests require an owner session and return `404` for a missing channel. The JSON fields are `language`
(1–80 characters), `style` (1–2,000 characters), and `max_characters` (an integer from 1 to 4,096).
New and existing channels start with `English`, `Clear and concise`, and `1500`.
The response also includes `auto_publish`, a boolean that defaults to `false` (owner review).
Send `true` to opt the channel into automatic publishing or `false` to require review.
Omitting `auto_publish` or sending `null` preserves the channel's current choice. This endpoint only saves settings.

`GET /api/v1/channels/{id}/evidence-policy` returns the channel's evidence policy. `PUT` on the same path replaces
the policy and returns it. Both require an owner session and return `404` for a missing channel.
The request and response share the following JSON format.

- `{"mode":"primary_or_corroborated"}` (default for new and existing channels)
- `{"mode":"two_independent_sources"}`
- `{"mode":"minimum_score","percent":80}` (integer from 0 to 100)

Invalid policies return `422`. Updating the policy preserves the channel's publication preferences.

### Collection schedule

`GET /api/v1/channels/{id}/collection-schedule` returns the saved interval. `PUT` replaces it and returns the result.
Send `{"interval_minutes":60}` for hourly collection or `{"interval_minutes":null}` for manual collection (the default).
The field is required and accepts null or a whole number from 1 to 4,294,967,295. Invalid settings return `422`.
Both operations require an owner session and return `404` for an unknown channel.
With an interval set, the server collects each subscribed feed in the background. A feed with no previous scheduled
attempt is due immediately. The interval counts from the end of the last scheduled attempt, including a feed failure.
Changing the interval updates when existing subscriptions are due. Switching to manual stops new scheduled attempts.
An attempt already in progress can finish. Manual collection is available in either mode and leaves the schedule intact.

### RSS sources

Use `POST /api/v1/channels/{id}/rss-sources` with `{"url":"https://example.org/feed.xml"}` to subscribe a channel.
The response returns `201` with the subscription ID and normalized URL. Use public HTTP or HTTPS feed addresses
without embedded credentials. Fragments are removed and the normalized URL is limited to 2,048 bytes.
An invalid address returns `422`. A duplicate address in the same channel returns `409`.

The optional boolean `authoritative` defaults to false. The subscription and list responses include this field.
An owner can update it with `PUT /api/v1/channels/{id}/rss-sources/{source_id}/authority` and
`{"authoritative":true}` or `{"authoritative":false}`. Success returns the updated subscription.
A missing subscription or one in another channel returns `404`. An invalid body returns `422`.

`GET` on the same path lists subscriptions by ID. `DELETE /api/v1/channels/{id}/rss-sources/{source_id}`
removes that channel's subscription and returns `204`. All three operations require an owner session.
A missing channel or subscription returns `404`.

`GET /api/v1/channels/{id}/rss-sources/{source_id}/entries` fetches the saved feed on demand for the owner.
The JSON array contains `article_url`, `title`, `body`, and `published_at` (UTC, RFC 3339). Missing fields other than
the URL are returned as `null`. The body can contain source HTML. A valid empty feed returns `[]`.
The request returns `404` for an unknown subscription in that channel and `502` for a blocked or failed feed.
Downloads have a 15-second timeout and a 4 MiB decoded body limit. The client filters local network addresses during
DNS resolution and on redirects. It connects directly to the feed host.

`POST` on the same entries path fetches the feed and saves its materials in one database transaction after download.
It returns `200` with the number of new materials, for example `{"inserted":3}`. A repeat or empty feed returns zero.
Collection uses the same access rules and upstream error responses as preview.

### Web search

`GET` and `PUT /api/v1/channels/{id}/web-search/schedule` read and replace the channel's search interval.
Both require an owner session. The request and response format matches the RSS collection schedule.
Send `{"interval_minutes":60}` for hourly searches or `{"interval_minutes":null}` for manual searches (the default).
The server can start the first scheduled search as soon as it has a master key and a saved Brave credential.
Each scheduled attempt uses the current channel topic and collects the resulting articles.
The next interval starts when the attempt finishes, including after a provider error. Manual searches leave this
interval untouched. Disabling the schedule allows an in-progress attempt to finish.

`POST /api/v1/channels/{id}/web-search` previews the first page of web results for the saved channel topic.
It requires an owner session and takes no body. Each call uses the deployment's Brave Search account.
The server joins the first 75 words and fits them into 600 Unicode characters, keeping whole words where possible.
These limits follow the [Brave Web Search API](https://api-dashboard.search.brave.com/api-reference/web/search/get).

The response lists `article_url`, `title`, and nullable `description` in provider order.
Only HTTP(S) links without embedded credentials are included. An empty search returns `[]`.
The preview leaves the channel's material collection untouched. An unknown channel returns `404`, a missing master
key or Brave credential returns `503`, and a failed provider request or invalid response returns `502`.

`POST /api/v1/channels/{id}/web-search/collect` runs a fresh search and downloads articles from the first page
(up to 20 results). It takes no body and uses the same owner session and credential as preview. The response can be
`{"inserted":2,"skipped":1,"failed_urls":["https://example.org/unavailable"]}`. Skipped results are duplicate URLs
within the page or materials already stored for this channel, including those collected through RSS.

Each download uses the RSS network restrictions, 15-second timeout, and 4 MiB body limit. Supported media types are
HTML, XHTML, and plain text. The server uses the declared HTTP charset or UTF-8 by default. It saves the page body
with the search title and original result URL. HTML retains its source markup. A failed page leaves the remaining
results eligible for collection. Each insert commits separately, so a retry skips previously saved articles.

### Collected materials

An owner can import a public article directly with `POST /api/v1/channels/{id}/materials`.
Send `{"article_url":"https://example.org/story"}`. A new import returns `201` with the material ID, e.g. `{"id":42}`.
If the channel already has that URL from any source, the server returns `200` with the same ID and keeps the original
content. The import uses the same download limits and media types as web search and requires no search credential.
A new material stores the submitted article URL and downloaded body. Its title and publication date are null.
An invalid link returns `422`, a missing channel returns `404`, and a blocked or unreadable document returns `502`.

`GET /api/v1/channels/{id}/materials` lists saved materials in descending ID order. Each item contains `id`,
`article_url`, `title`, nullable `event_id`, `classification_review_required`, and `matching_event_ids`.
The default page size is 50. Set `limit` to 1–100 and pass the last ID from the
previous page as `before_id` to continue. For example, `?limit=20&before_id=135` returns IDs below 135.
Add `queue=classification_review` to list only materials awaiting a choice between matching events.
Keep this filter when paging. An empty page returns `[]`. An invalid queue or pagination value returns `400`.

Each item's `matching_event_ids` lists the matches from its last ambiguous comparison, in comparison order.
Reading the queue or the material details makes no model call. Assignment or reassessment clears the list.
Materials already awaiting review before the upgrade keep their flag and have an empty list until compared again.

`GET /api/v1/channels/{id}/materials/{material_id}` also returns `body`, `published_at`, `collected_at`, and
`feed_urls`. Dates use RFC 3339 in UTC. The title, body, and publication date may be `null`. The body can contain
source HTML. Feed URLs remain available after removing a subscription. Both endpoints require an owner session
and return `404` for a missing channel or a material outside the requested channel.

### Material assessment

`POST /api/v1/channels/{id}/materials/{material_id}/assessment` takes an empty body and requires an owner session.
Each call sends the channel topic, current time, publication date (when known), up to 1 KiB of title and the first
16 KiB of article text to the selected model. For HTML, the server extracts text from the first article, main
element, or body, in that order. Cloud models receive this data through the provider's API.
The response contains `relevance`, `timeliness`, `interest` (each `low`, `medium`, `high`, or `unknown`)
and a short `reason`. Each successful call saves its result before returning it. If two calls overlap, the last
successful write wins. A failed refresh preserves the previously saved assessment.

An authenticated `GET` on the same path reads the saved record without contacting the provider. The `result` field
contains the POST response. The other fields are the original `topic`, `provider`, `model`, and `assessed_at`
(the UTC timestamp supplied to the model). Changing the topic or model settings preserves this record.
GET returns `404` if the material has no saved assessment.

A missing material or one outside the channel returns `404`. Model configuration and upstream errors use the same
status codes as the model probe. An invalid assessment from the provider returns `502`.

An owner can read or replace `/api/v1/channels/{id}/assessment-settings` with `GET` or `PUT`.
The body is `{"enabled":true}` or `{"enabled":false}` (default). Enabling background assessment includes
previously collected materials without an assessment. Each model call can consume provider quota.
The worker starts when a model is selected. Cloud providers also require a master key and a saved provider key.
Each server processes one material at a time, starting with the lowest eligible material ID. A failed attempt
can retry after 15 minutes. An interrupted job is reclaimed after its lease expires. Disabling the setting stops
new claims and lets an in-progress assessment finish. Manual requests remain available.

### Event grouping preview

An owner can call `POST /api/v1/channels/{id}/events/preview` with `{"material_ids":[11,23,37]}`.
Select 2–8 distinct positive material IDs from that channel. Materials can be assessed or unassessed.
Each preview sends one request to the selected model with the IDs, publication dates when known, up to 1 KiB
of each title and up to 4 KiB of each article's text. A cloud request can consume provider quota.

A response such as `{"groups":[[11,23],[37]]}` places each selected material in exactly one group.
The model is instructed to keep a report separate when the evidence for a match is insufficient.
Members are sorted by ID and groups by their lowest ID. The preview is returned directly without saving groups.

An invalid selection returns `422`. A missing material or one outside the channel returns `404`.
Provider and configuration errors use the model probe's status codes. An invalid partition returns `502`.

### Saved events

Send reviewed groups to `POST /api/v1/channels/{id}/events`, for example `{"groups":[[11,23],[37]]}`.
The batch accepts 1–8 distinct positive material IDs from the channel. Each group needs at least one member.
The owner can use the preview response directly or edit the groups first. Saving makes no model request.

The response is an array such as `[{"id":4,"material_ids":[11,23]},{"id":5,"material_ids":[37]}]`.
Creating any event returns `201`. Repeating the same memberships in any order returns `200` and their existing IDs.
A partial overlap with a saved event returns `409`. A missing material or one outside the channel returns `404`.
Invalid groups return `422`. An error leaves the entire batch unchanged.

`GET /api/v1/channels/{id}/events/{event_id}` reads one saved event and its sorted material IDs.
An unknown event or one in another channel returns `404`. All event endpoints require an owner session.

### Finding events for review and delivery reconciliation

`GET /api/v1/channels/{id}/events` lists events by descending ID. Use `limit` (1–100, default 50) and
`before_id` (exclusive) to page through the results. Keep the same filter and use the last event ID as the next
cursor. An empty page returns `[]`, an unknown channel returns `404`, and an invalid query returns `400`.

Omit `queue` to see all events, including events still awaiting preparation. Two filters support owner actions.

- `?queue=review` lists events whose latest draft is pending and whose latest delivery is absent or `not_sent`.
  A pending draft can also qualify for automatic publishing when the channel permits it.
- `?queue=unconfirmed` lists events whose latest Telegram attempt is unconfirmed, including sends in progress.
  Use the event's delivery endpoint to reconcile the outcome after the request finishes.

Each item contains `id`, `title`, `material_count`, `draft`, and `delivery`. The title is the saved evidence claim
when available, otherwise the title or URL of the material with the highest ID. The latest draft summary contains
`version` and `review_status`. The latest delivery has the same fields as the event delivery endpoint, including the
attempted revision. Either summary can be `null`. Status reflects the records at the time of each request.

### Adding a material to an event

An owner can attach one material with an empty `PUT /api/v1/channels/{id}/events/{event_id}/materials/{material_id}`.
It returns `200` with `{"event_id":4}`, including when repeated. A missing event or material in the requested channel
returns `404`. A material assigned to another event returns `409`. The eight-material preview limit applies per request.
An event can grow beyond eight members.

An empty `POST /api/v1/channels/{id}/materials/{material_id}/classify` chooses and saves an event for the owner.
PostgreSQL searches assigned articles throughout the channel using a trigram index on their title, the HTML title
of an imported article, or its opening text. The closest matching articles nominate their events. Remaining places
go to representatives of recently created events. The model compares at most seven distinct events in one request.
Different wording or languages can still hide a match. The owner can choose any event or merge a duplicate later.

A unique match joins the event. A singleton result creates a new event. If there are no candidates, the server creates
the first event without calling the model. Classifying an assigned material returns its existing event without a call.
Success returns the same membership object as explicit attachment. If several events match, the material enters the
classification review queue. The server returns `409` with their IDs, for example `{"matching_event_ids":[14,9]}`.
Inspect those events and attach the material to the chosen event, or save it as a new single-material event.
If the candidate list changes during inference, the server returns an empty `409` and the owner can retry.
A concurrent assignment of the material is preserved. Model errors use the grouping preview's status codes.

### Merging duplicate events

Use `PUT /api/v1/channels/{id}/events/{target}/merged-events/{source}` to move all articles to the surviving target.
Success returns its `event_id`, including after a repeat request. The retired event remains readable with an empty
`material_ids` list and a `merged_into` link. Its draft history stays at the old ID. Check the combined evidence
before preparing another draft. Saved match suggestions follow the surviving event.
A queued or unconfirmed delivery on either event returns `409`. A published event can serve as the target only.
Both events must belong to the same channel. A missing event returns `404`.

### Automatic event classification

An owner can enable background grouping with `PUT /api/v1/channels/{id}/classification-settings` and
`{"enabled":true}`. Use `GET` to read the setting. It defaults to false. Enabling it includes existing unassigned
materials. A manual or automatic assessment must match the channel's current topic and rate all three criteria
`medium` or `high`. After a topic change, reassess an older article to make it eligible for the new topic.

The worker uses the same archive search and matching rules as manual classification. Comparing against existing
events requires a configured model and can consume provider quota. A changed candidate list can retry after five
seconds, a failed comparison after 15 minutes, and an interrupted attempt after its lease expires.
Disabling grouping prevents the worker from saving an in-flight result while the setting is disabled.

Multiple matches set `classification_review_required` in the material list and detail. The worker skips the material
until the owner assigns it or saves a new assessment. Both actions remove it from the classification review queue.
Retrying manual classification compares current candidates again and can assign the material if the ambiguity clears.

### Event evidence

An owner can send an empty `POST /api/v1/channels/{id}/events/{event_id}/evidence` to check and save the event's
central claim against its collected sources. One model request includes the eight highest material IDs (or all
members of a smaller event), their article URLs, publication dates, up to 1 KiB per title and 4 KiB of text per
article. The model works from these excerpts. The check makes no additional web searches.

The response contains `report`, `total_materials`, `authoritative_material_ids`, and `policy_accepted`.
The authority list identifies reviewed materials whose stored title, body, and publication date were supplied by
a currently authoritative channel feed. One such supporting material can satisfy any of the three evidence policies.
Changing or removing the subscription takes effect on the next read. After upgrading, a feed must deliver a matching
entry again for its earlier material to qualify.

The report includes `claim`, `reason`,
nullable confidence `score` (0–100), `provider`, `model`, `checked_at`, and `sources`. Each source includes its
`material_id`, saved `article_url`, `role` (primary, supporting, contradicting, or inconclusive), and nullable
`origin_id`. Supporting reports attributed to the same original reporting share one representative material ID.
Unknown origins do not count toward independent corroboration.

`GET` on the same path returns the last saved report and evaluates the current channel policy without a model call.
Any material contradiction or incomplete coverage sets `policy_accepted` to false. Compare the number of sources
with `total_materials` to see whether the report covers the whole event. Larger events require owner review.

Both requests return `404` for an unknown event or one outside the channel. GET also returns `404` before the first
successful check. A membership change during inference returns `409`, and an invalid provider response returns `502`.
A failed refresh preserves the previous report. Concurrent successful checks for the same membership keep the last
saved report. Model configuration errors use the model probe's status codes.

### Automatic event preparation

Use an owner session to GET or PUT `/api/v1/channels/{id}/preparation-settings`.
Send `{"enabled":true}` to prepare events in the background. Channels start with this setting disabled.
Enabling it includes existing events that have materials and no draft. Select a model first.
Cloud models also require a master key and the corresponding saved credential.

The worker saves an evidence report, then creates a pending first draft when at least one source supports the claim.
It reuses a saved report and checks again if new materials join the event before the first draft.
A report without support stays available for review. A manual evidence check can also supply a new report.
Once any draft exists, the owner controls further revisions. Preparation and scheduled delivery have separate settings.

A failed model call becomes eligible for retry after 15 minutes. Disabling preparation discards in-flight results.
Saving a manual report during preparation takes precedence over the background result.

### Event drafts

An owner can generate a draft with `POST /api/v1/channels/{id}/events/{event_id}/draft`.
Send `{"expected_version":0}` for the first draft or the latest version number for a revision. Success returns
`201` with the new version, final plain text, language, style, character limit, generator, timestamp, and the
evidence snapshot. Each successful request creates one immutable revision for owner review.

Generation requires a saved evidence report with at least one primary or supporting material. Reports with
contradictions or incomplete coverage can produce a draft for review. The model receives the claim, assessment
reason, source roles, coverage count, policy result, language, style, and remaining character budget.
The server appends the stored URLs of supporting, primary, and contradicting materials, one per line.
The channel limit includes the body, separators, and links, counted in Unicode characters.

`GET` on the same path reads the latest version. Append `?version=1` to read a specific revision.
A missing event or requested draft returns `404`. A missing report, supporting source, or model returns `409`.
A stale version or a change to the evidence snapshot or format during generation also returns `409`.
If citations leave no space for text, generation returns `422` before calling the provider.
An invalid or oversized model reply returns `502`. The previous draft stays available after a failed request.

### Editing and reviewing a draft

To edit the latest version, send `PUT` to the draft endpoint with `expected_version` and `text`.
Start with the full text returned by GET. Edit the body and keep the blank line and source URLs at the end.
The server applies the same text and length checks as generation. A successful edit returns `201` with a new pending
revision. Submitting the same normalized text returns the existing revision with `200` and preserves its review.
Each edit retains the original model, generation time, and evidence, and sets `edited_at` to the time of the edit.
Generated revisions, including those created before this feature, have a null `edited_at`.

To record a decision, send `PUT /api/v1/channels/{id}/events/{event_id}/draft/review`, for example
`{"expected_version":2,"status":"approved"}`. Use `rejected` to decline the revision or `pending` to reopen it.
Success returns `204`. Read `review_status` on the draft to see the decision. It belongs to that revision.
New revisions and drafts upgraded from earlier databases start as `pending`.

Both operations require an owner session and the latest positive version number. A missing draft returns `404`
and an outdated version returns `409`. Changed edits and approvals also return `409` if the format or evidence
snapshot has changed since generation. Generate a new revision to review the updated inputs. The owner may approve
a current report that needs manual review, including one with contradictions. An approval records a decision only.

### Telegram destination

Store the bot token at `/api/v1/integrations/telegram/credential`. Add the bot as a channel administrator with
permission to post messages. An owner can then link an Izvod channel with
`PUT /api/v1/channels/{id}/telegram-destination`. Send `{"chat_id":"@channel_name"}` for a public channel
or a negative JSON integer such as `{"chat_id":-1001234567890}` for a channel with a known ID.

The server identifies the bot, resolves the channel, and checks the bot's membership using the
[Telegram Bot API](https://core.telegram.org/bots/api#getchatmember). Success returns a `destination` object with
`chat_id`, `title`, `bot_id`, and `verified_at`. The numeric chat ID survives username changes. Repeating PUT with
the stored ID checks current permissions, including after replacing the bot token.

GET reads the saved snapshot locally and returns `{"destination":null}` for an unlinked channel. DELETE clears the
link and returns `204`. All three methods require an owner session and return `404` for an unknown Izvod channel.
PUT returns `503` for a missing token or master key, `422` for a rejected token, invalid channel, or insufficient
rights, and `502` for a Telegram service failure. A failed check preserves the previous link. If the saved destination
changes during verification, PUT returns `409`.

### Publishing an approved draft

An owner can publish with `POST /api/v1/channels/{id}/events/{event_id}/delivery`. Send the approved version
and the linked chat and bot IDs as displayed, for example
`{"expected_version":3,"expected_chat_id":-1001234567890,"expected_bot_id":41}`.
If the destination changes before reservation, the server returns `409`.
The latest revision must be approved and its evidence and format must still be current. The channel must be linked.
Izvod sends the stored plain text, including its citations, in one message using
[sendMessage](https://core.telegram.org/bots/api#sendmessage).

A successful response includes the attempt ID, revision, bot, chat, and Telegram message ID.
Repeating POST for the published revision and destination returns the same receipt.
Another revision of that event returns `409`. GET on the same URL reads the most recent attempt.
It returns `404` before the first attempt.

| State | Owner action |
| --- | --- |
| `queued` | A scheduled post is waiting for its turn. Refresh to see the result. |
| `sent` | Use `chat_id` and `message_id` to locate the post. |
| `not_sent` | Correct the reported problem and repeat POST. |
| `unconfirmed` | Wait for the request to finish, then inspect the recorded chat for the post. |

For an unconfirmed attempt, submit the result of the inspection with PUT on the same URL.
Use `{"attempt_id":7,"outcome":"sent","message_id":52}` if the post exists.
Use `{"attempt_id":7,"outcome":"not_sent"}` only after confirming its absence. This permits a new POST.
PUT returns `409` if the attempt is sending, already resolved, or belongs to another event.
Telegram can accept a message for delayed delivery and initially return message ID zero. Keep the attempt
unconfirmed while delivery is still possible. [Telegram Message](https://core.telegram.org/bots/api#message).

### Scheduled Telegram publication

Use an owner session to GET or PUT `/api/v1/channels/{id}/publication-schedule`. PUT replaces the entire schedule.
For example, this schedules a post on Monday at 09:30 and Friday at 17:00 in Moscow.

```json
{
  "time_zone": "Europe/Moscow",
  "slots": [{"weekday": 1, "time": "09:30"}, {"weekday": 5, "time": "17:00"}]
}
```

Use a named time zone recognized by PostgreSQL, ISO weekdays (Monday = 1, Sunday = 7), and 24-hour `HH:MM` times.
Duplicate slots, invalid times, and unknown zones return `422`. GET and PUT return slots in weekday and time order.
Channels start with `{"time_zone":"UTC","slots":[]}`. Save an empty list to turn off scheduled delivery.

Link a Telegram destination and configure the bot credential before the first slot. With `auto_publish: false`,
only owner-approved drafts qualify. With `auto_publish: true`, a pending draft also qualifies if its current evidence
passes the channel policy. Rejected revisions always stay out of the queue. The worker considers only the latest
revision, rechecks its evidence and format, and chooses the eligible event with the lowest ID.

The scheduler reserves eligible drafts in PostgreSQL during the current local minute. A separate worker sends queued
attempts, including after restart. It skips a queued post if its weekly time was removed, the destination changed,
or the revision, format, evidence or approval no longer qualifies. A skipped attempt is recorded as `not_sent`.
A missed slot expires. A reserved slot is consumed even
if Telegram rejects the send. A repeated local time during a clock change permits only one reservation.
Use the event delivery endpoint to inspect or reconcile the attempt.

## Runtime and migrations

Set `POSTGRES_PASSWORD` in `.env` or the environment used to run Compose. `POSTGRES_DB` and `POSTGRES_USER` are
optional and default to `izvod`. PostgreSQL uses these settings when initializing an empty data volume. Changing them
later does not rename the existing database, change its user, or reset its password.

New Compose volumes use an application role that owns its database without cluster admin rights. To upgrade a volume
from the previous Izvod setup, run `make restrict-db-role` with its original database settings, then run `make up`.
The upgrade retains the data and application login, and moves the bootstrap role to a local admin login without
a password. The database health check requires the application login to have no superuser rights.

Compose publishes the server on the host's loopback address. Set `IZVOD_PORT` in `.env` or the environment to change
the host port. Inside the app container, the HTTP port is fixed. Set `RUST_LOG` to adjust logging.
`make logs` and `make down` work without the database password.
`GET /health` returns `200` while the server is running. `GET /ready` returns `200` when PostgreSQL responds
and `503` when it does not.

The PostgreSQL installation must include the bundled `pg_trgm` and `btree_gist` extensions for archive search.
The server applies embedded SQLx migrations before it starts accepting requests. Use `make migrate` to run the same
migrations without starting the HTTP server. Group small, related schema changes in one pending file under
[migrations](../crates/adapters/migrations/). Use a new numbered file for a separate schema change or to extend an
already released schema. Keep released migrations immutable and use the `izvod` schema for application tables.
The initial schema uses `public._izvod_migrations`. Startup reconciles known earlier development checksums.
Older databases can retain `public._sqlx_migrations` as their prior history.

Compose passes database connection settings to the app as `PG_HOST`, `PG_DB`, `PG_USER`, and `PG_PASS`.
When starting the server outside Compose, set `IZVOD_BIND_ADDR` to the listen address and port. The app also reads
standard PostgreSQL variables such as `PGHOST`, `PGPORT`, `PGDATABASE`, `PGUSER`, and `PGPASSWORD`. The app-specific
variables take precedence when set. SQLx looks up `.pgpass` using the resolved settings when no password is supplied.
Use `PGHOST` for Unix-domain socket paths.
