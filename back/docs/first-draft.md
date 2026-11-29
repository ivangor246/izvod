# Review your first draft

This walkthrough takes one public article through evidence checking, drafting, and owner approval.
Use a fresh local Izvod installation, an Ollama instance with a chat model installed, and an article reporting a
specific event firsthand. Run the examples in the same Bash session with curl and jq installed.

## Start Izvod and sign in

From the repository root, copy `.env.example` to `.env` and set `POSTGRES_PASSWORD`.
If you run Ollama on the host, make sure the app container can reach it at `http://host.docker.internal:11434`.
For an Ollama instance at another address, set `IZVOD_OLLAMA_URL` before starting the stack.

```bash
make up
make set-owner-password
```

Enter an owner password of 15–128 characters. Sign in below using that password. Adjust the base URL if you changed
`IZVOD_PORT`. The helper keeps the session cookie in a temporary file for the following requests.

```bash
base=http://localhost:3000/api/v1
cookies=$(mktemp)
trap 'rm -f -- "$cookies"' EXIT
api() {
    local method=$1 path=$2
    shift 2
    curl --silent --show-error --fail-with-body --cookie "$cookies" --request "$method" "$base/$path" "$@"
}

IFS= read -rsp 'Owner password: ' password
printf '\n'
printf '%s' "$password" | jq -Rs '{password: .}' | api POST auth/session --cookie-jar "$cookies" --json @-
unset password
api GET auth/session
```

Both session calls return an empty body on success. If curl reports an HTTP error, resolve it before continuing.

## Select a model and create a channel

Enter the exact model name installed in Ollama. The probe sends a short request before you collect anything.
For a cloud provider, follow [Model selection](development.md#model-selection) instead.

```bash
IFS= read -rp 'Ollama model: ' model
jq -n --arg model "$model" '{provider: "ollama", model: $model}' | api PUT settings/model --json @-
api POST settings/model/test
```

Create a channel for your topic. Keep its returned ID for the remaining commands.

```bash
channel=$(api POST channels --json '{"name":"Observatory","topic":"Astronomy"}' | jq -er '.id')
materials="channels/$channel/materials"
events="channels/$channel/events"
```

## Import a source and check the evidence

Use the public URL of the specific article. The first classification in a new channel creates an event for it.

```bash
IFS= read -rp 'Article URL: ' article
material=$(jq -n --arg url "$article" '{article_url: $url}' | api POST "$materials" --json @- | jq -er '.id')
event=$(api POST "$materials/$material/classify" | jq -er '.event_id')
api POST "$events/$event/evidence" | jq '{claim: .report.claim, reason: .report.reason, sources: .report.sources}'
```

Read the claim and compare it with the original article. Drafting requires at least one source marked `primary` or
`supporting`. If the report lacks support, import another report about the same event, attach it, and check the evidence
again. See [Adding a material to an event](development.md#adding-a-material-to-an-event).

## Review the exact version

```bash
draft=$(api POST "$events/$event/draft" --json '{"expected_version":0}')
jq -er '.text' <<< "$draft"
version=$(jq -er '.version' <<< "$draft")
api GET "$events?queue=review" | jq
```

Read the full text, including its source links. If it is ready, approve the version you just read.
A successful approval returns an empty body. The next command reads the saved decision.

```bash
jq -n --argjson v "$version" '{expected_version: $v, status: "approved"}' |
    api PUT "$events/$event/draft/review" --json @-
api GET "$events/$event/draft?version=$version" | jq '{version, review_status}'
api DELETE auth/session
```

A newly created channel has an empty publication schedule. The approved post stays in Izvod until you choose to
publish it. See [Telegram destination](development.md#telegram-destination) to link a channel and
[Publishing an approved draft](development.md#publishing-an-approved-draft) to send the reviewed version.
