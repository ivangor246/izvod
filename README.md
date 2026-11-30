# Izvod

Izvod (Извод) is an open-source, self-hosted tool for turning source material into Telegram posts with AI.

The backend collects material from RSS, web search, and individual article links. It groups coverage of the same event
and assesses the evidence.
In the dashboard, you can generate a draft with source links, edit and approve it, and publish it to Telegram.
Use the [event list](back/docs/development.md#finding-events-for-review-and-delivery-reconciliation) to find pending
drafts and unconfirmed sends. See [Publishing an approved draft](back/docs/development.md#publishing-an-approved-draft)
for the publishing workflow.

On a channel's **Events** page, enable **Automatic draft preparation** to
[prepare its first drafts](back/docs/development.md#automatic-event-preparation) from supporting sources.
You can also set a weekly publication schedule for each channel.
The default mode requires owner approval.
Enable automatic publishing to include drafts that meet the channel's evidence policy.
See [Scheduled Telegram publication](back/docs/development.md#scheduled-telegram-publication).

Use the web dashboard to create and edit channels. In each channel's publication settings, choose the post language,
writing style, character limit, and whether scheduled posts require owner approval.
Open **Materials** for a channel to import an article by URL or browse its collected articles, source links, and text.
From **Materials**, open **RSS feeds** to subscribe to RSS or Atom feeds, preview entries, and collect articles.
Use **RSS collection schedule** to set the interval in minutes. Leave it empty for manual collection.
Open **Web search** from **Materials** to preview Brave Search results for the channel topic. **Search and collect**
runs a fresh search and reports new articles, skipped duplicates, and failed URLs. Use **Web search schedule** to set
a search interval independently of RSS.
Open an article to read its saved assessment or ask the selected model to rate relevance, timeliness, and interest.
Choose **Automatic assessment** on the materials page to include new and previously collected articles without ratings.
Enable **Automatic grouping** on the same page to group assessed materials that qualify for the channel's current topic.
Choose **Find matching event** in a material's details to classify it. Use **Needs event review** to find ambiguous
matches, inspect the latest article from each suggested event, and assign the material or create a separate event.
Use **Choose an existing event** in an unassigned article to browse all events in its channel. Expand an event to
inspect its latest article and assign the material. **Create separate event** saves the article as a new event.
To group several articles together, select up to eight in **Materials**, including articles on different pages.
Choose **Group selected materials** to arrange them manually or ask the model for a suggestion, then save the groups.
Open **Events** to browse grouped articles and their sources. Filter by drafts awaiting review or by unconfirmed
Telegram deliveries. Each entry shows the latest draft and delivery status when available.
Open an event to read its evidence report or choose **Check evidence** to compare the claim with its sources.
Choose **Open draft** to generate or edit a post, read earlier revisions, and approve or reject the version shown.
Source links are included in the character limit and preserved when editing the body.
Open **Telegram delivery** to publish the approved revision or read its receipt. For an unconfirmed attempt,
inspect the recorded chat and enter the result there before retrying.
Use **Evidence policy** in the channel list to set the source or score requirement for automatic publishing.
Choose **Schedule** to set weekly times in the channel's time zone. Save an empty schedule to turn off scheduled posts.
After [setting the server master key](back/docs/development.md#integration-credentials), open **Integration keys**
to manage the shared Telegram bot token, search key, and AI provider keys. Grant the bot posting rights in the target
channel, then choose **Telegram** in the channel list to link it by username or numeric ID.

Open **AI model** to choose the provider and model ID for all channels. Save the selection, then use
**Test saved model** to send a short request. For local models, see
[Ollama setup](back/docs/development.md#model-selection).

## Run locally

With Docker Compose and Make installed, copy `.env.example` to `.env` and set `POSTGRES_PASSWORD`.
Run `make up`. On a fresh installation, set the owner password with `make set-owner-password`.
Open `http://localhost:3000/` to sign in. Check database readiness at `/ready`.
Use `make logs` to see recent logs and `make down` to stop the stack while keeping its data.

Follow [Review your first draft](back/docs/first-draft.md) to sign in, import an article, check its evidence,
and approve a post with source links using a local Ollama model.

## Development

Install Rust through `rustup` and use `make help` to list the available commands. See
[Backend development](back/docs/development.md) for build, test, and server configuration details.
See [Dashboard development](front/docs/architecture.md) for the frontend commands.

## License

You may use Izvod under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE).
