# Izvod

Izvod (Извод) is an open-source, self-hosted tool for turning source material into Telegram posts with AI.
It collects articles from RSS, web search, and individual links. In the dashboard, you can group coverage of the
same event, check it against its sources, and review a draft before publishing. Each channel has its own topic,
writing style, evidence policy, and publication schedule.

## Run locally

With Docker Compose and Make installed, copy `.env.example` to `.env` and set `POSTGRES_PASSWORD`.
Run `make up`. On a fresh installation, set the owner password with `make set-owner-password`.
Open `http://localhost:3000/` and sign in. Use `make logs` to see recent logs and `make down` to stop the stack
while keeping its data. The database readiness endpoint is `/ready`.

## Review your first draft

1. Open **AI model**, select a provider, enter the model ID, and save. Use **Test saved model** to check the
   connection. For a local model, follow [Ollama setup](back/docs/development.md#model-selection).
   For a cloud model, [configure the provider key](back/docs/development.md#integration-credentials) first.
2. Choose **Create channel** and enter a name and topic. Open the channel's **Materials**, paste a public article URL,
   and choose **Import article**. For this walkthrough, use a firsthand report of a specific event.
3. Choose **View material**, then **Create separate event**. Follow the **Event #** link that appears in the card.
4. Choose **Check evidence**. Compare the claim with the cited article. Draft generation requires at least one
   primary or supporting source. If needed, import another account, assign it to this event, and check again.
5. Choose **Open draft**, then **Generate draft**. Read the text and source links. When ready, choose **Approve**
   and check that the displayed revision is marked **Approved**.

A new channel starts with an empty publication schedule. To send the post, link a Telegram destination and open
**Telegram delivery**. See the [dashboard guide](front/docs/workspace.md) for publishing, scheduling, and automation.
For the same review workflow using the HTTP API, see the [API walkthrough](back/docs/first-draft.md).

## Development

Install Rust through `rustup` and use `make help` to list the available commands. See
[Backend development](back/docs/development.md) for build, test, and server configuration details.
See [Dashboard development](front/docs/architecture.md) for the frontend commands.

## License

You may use Izvod under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE).
