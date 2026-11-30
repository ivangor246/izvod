#!/bin/sh
set -eu

project_root=$(CDPATH='' cd "$(dirname "$0")/../.." && pwd)

export COMPOSE_PROJECT_NAME="izvod-runtime-$(date +%s)-$$"
export IZVOD_TEST_IMAGE="$COMPOSE_PROJECT_NAME-app:runtime-test"
unset POSTGRES_DB POSTGRES_USER
export POSTGRES_PASSWORD='runtime+@?pass&word'
export IZVOD_PORT=0
export IZVOD_MASTER_KEY="$(python3 -I -c 'import secrets; print(secrets.token_hex(32))')"

compose() {
    docker compose --env-file /dev/null --file "$project_root/compose.yaml" \
        --file "$project_root/back/scripts/fixtures/postgres-port.yaml" "$@"
}

cleanup() {
    result=$?
    if [ "$result" -ne 0 ]; then
        compose logs --tail=50 || true
    fi
    compose down --volumes || result=1
    if docker image inspect "$IZVOD_TEST_IMAGE" >/dev/null 2>&1; then
        docker image rm "$IZVOD_TEST_IMAGE" >/dev/null || result=1
    fi
    exit "$result"
}

status() {
    endpoint=$1
    shift
    curl --noproxy '*' --silent --show-error --max-time 5 \
        --output /dev/null --write-out '%{http_code}' "$@" "http://$host_address/$endpoint"
}

expect_status() {
    endpoint=$1
    expected=$2
    shift 2
    actual=$(status "$endpoint" "$@")
    if [ "$actual" != "$expected" ]; then
        printf 'Expected /%s to return %s, got %s\n' "$endpoint" "$expected" "$actual" >&2
        exit 1
    fi
}

wait_for() {
    message=$1
    shift
    attempt=1
    until "$@"; do
        if [ "$attempt" -eq 20 ]; then
            printf '%s\n' "$message" >&2
            exit 1
        fi
        attempt=$((attempt + 1))
        sleep 1
    done
}

is_ready() {
    [ "$(status ready)" = 200 ]
}

database_query() {
    compose exec -T db psql -w -X -U izvod -d izvod -At -v ON_ERROR_STOP=1 -c "$1"
}

database_true() {
    [ "$(database_query "$1")" = t ]
}

expect_owner_password_setup() {
    hash_query='SELECT password_hash FROM izvod.owner_credentials'
    printf '%s\n' 'initial test passphrase' | compose run --rm -T --no-deps app set-owner-password
    database_true "SELECT starts_with(password_hash, '\$argon2id\$') FROM izvod.owner_credentials"
    initial_hash=$(database_query "$hash_query")

    if printf '%s\n' 'too short' | compose run --rm -T --no-deps app set-owner-password; then
        printf 'Expected the owner password command to reject a short password.\n' >&2
        exit 1
    fi
    [ "$(database_query "$hash_query")" = "$initial_hash" ]

    printf '%s\n' 'replacement test passphrase' | compose run --rm -T --no-deps app set-owner-password
    database_true "SELECT starts_with(password_hash, '\$argon2id\$') FROM izvod.owner_credentials"
    [ "$(database_query "$hash_query")" != "$initial_hash" ]
}

open_owner_session() {
    curl --noproxy '*' --fail --silent --show-error --max-time 5 --dump-header - --output /dev/null \
        --header 'Content-Type: application/json' --data '{"password":"replacement test passphrase"}' \
        "http://$host_address/api/v1/auth/session" |
        sed -n 's/^[Ss]et-[Cc]ookie: \(__Host-izvod_session=[^;]*\);.*/\1/p'
}

expect_channels() {
    python3 -I - "$host_address" "$1" <<'PY'
import json
import sys
from urllib.error import HTTPError
from urllib.request import ProxyHandler, Request, build_opener

host, cookie = sys.argv[1:]
channels_url = f"http://{host}/api/v1/channels"
opener = build_opener(ProxyHandler({}))

def request(method, url, status, payload=None, authenticated=True):
    headers = {"Cookie": cookie} if authenticated else {}
    data = None
    if payload is not None:
        headers["Content-Type"] = "application/json"
        data = json.dumps(payload).encode()
    try:
        response = opener.open(Request(url, data=data, headers=headers, method=method), timeout=5)
    except HTTPError as error:
        response = error
    with response:
        assert response.status == status, f"{method} {url}: expected HTTP {status}, got {response.status}"
        if status in (200, 201):
            return json.load(response)

integrations_url = f"http://{host}/api/v1/integrations"
providers = ["brave-search", "telegram", "openai", "anthropic", "deepseek", "yandex"]
for provider in providers:
    credential = f"{integrations_url}/{provider}/credential"
    key = {"api_key": f"fixture-{provider}-key"}
    request("GET", credential, 401, authenticated=False)
    request("PUT", credential, 401, key, authenticated=False)
    request("DELETE", credential, 401, authenticated=False)
    assert request("GET", credential, 200) == {"configured": False}
    request("PUT", credential, 204, key)
    request("PUT", credential, 422, {"api_key": " "})
    assert request("GET", credential, 200) == {"configured": True}
    request("PUT", credential, 204, {"api_key": f"replacement-{provider}"})

for provider in providers:
    credential = f"{integrations_url}/{provider}/credential"
    assert request("GET", credential, 200) == {"configured": True}
    request("DELETE", credential, 204)
    request("DELETE", credential, 204)
    assert request("GET", credential, 200) == {"configured": False}
request("PUT", f"{integrations_url}/unknown/credential", 404, {"api_key": "fixture"})

model_url = f"http://{host}/api/v1/settings/model"
local = {"provider": "ollama", "model": "fixture:local"}
request("GET", model_url, 401, authenticated=False)
request("PUT", model_url, 401, local, authenticated=False)
request("DELETE", model_url, 401, authenticated=False)
request("POST", f"{model_url}/test", 401, authenticated=False)
request("POST", f"{model_url}/test", 409)
assert request("GET", model_url, 200) is None
for provider in ["openai", "anthropic", "deepseek", "yandex", "ollama"]:
    selection = {"provider": provider, "model": "fixture:local"}
    assert request("PUT", model_url, 200, {**selection, "model": " fixture:local "}) == selection
    assert request("GET", model_url, 200) == selection
    if provider != "ollama":
        request("POST", f"{model_url}/test", 503)
for invalid in [{**local, "provider": "brave-search"}, {**local, "model": " "}, ["ollama", "model"], {}]:
    request("PUT", model_url, 422, invalid)
assert request("GET", model_url, 200) == local
request("DELETE", model_url, 204)
request("DELETE", model_url, 204)
assert request("GET", model_url, 200) is None

request("GET", channels_url, 401, authenticated=False)
request("POST", channels_url, 401, {"name": "News", "topic": "Science"}, authenticated=False)
request("POST", channels_url, 422, {"name": " ", "topic": "Science"})
request("POST", channels_url, 422, ["News", "Science"])
request("POST", channels_url, 422, {"name": "News", "topic": "Science\0"})

first = request("POST", channels_url, 201, {"name": " News ", "topic": " Science "})
second = request("POST", channels_url, 201, {"name": "Reviews", "topic": "Books"})
assert type(first["id"]) is int and type(second["id"]) is int, "Expected integer channel IDs"
assert 0 < first["id"] < second["id"], "Expected distinct ascending channel IDs"
assert first == {"id": first["id"], "name": "News", "topic": "Science"}
assert second == {"id": second["id"], "name": "Reviews", "topic": "Books"}
assert request("GET", channels_url, 200) == [first, second], "Expected both created channels in ID order"

channel_url = f"{channels_url}/{first['id']}"
destination = f"{channel_url}/telegram-destination"
for method, body in [("GET", None), ("PUT", {"chat_id": "@news"}), ("DELETE", None)]:
    request(method, destination, 401, body, authenticated=False)
    request(method, f"{channels_url}/-1/telegram-destination", 404, body)
assert request("GET", destination, 200) == {"destination": None}
request("PUT", destination, 503, {"chat_id": -10042})
request("PUT", destination, 503, {"chat_id": "@news"})
for invalid in [{}, {"chat_id": 0}, {"chat_id": "https://t.me/news"}, {"chat_id": "@bad/name"}, ["@news"]]:
    request("PUT", destination, 422, invalid)
request("DELETE", destination, 204)
assert request("GET", destination, 200) == {"destination": None}

missing_url = f"{channels_url}/{second['id'] + 1}"
request("POST", f"{channel_url}/web-search", 401, authenticated=False)
request("POST", f"{missing_url}/web-search", 404)
request("POST", f"{channel_url}/web-search", 503)
request("POST", f"{channel_url}/web-search/collect", 401, authenticated=False)
request("POST", f"{missing_url}/web-search/collect", 404)
request("POST", f"{channel_url}/web-search/collect", 503)
publication_schedule = f"{channel_url}/publication-schedule"
empty = {"time_zone": "UTC", "slots": []}
weekly = {"time_zone": "Europe/Moscow", "slots": [{"weekday": 1, "time": "09:30"}]}
for method, payload in [("GET", None), ("PUT", weekly)]:
    request(method, publication_schedule, 401, payload, authenticated=False)
    request(method, f"{missing_url}/publication-schedule", 404, payload)
assert request("GET", publication_schedule, 200) == empty
assert request("PUT", publication_schedule, 200, weekly) == weekly
for invalid in [{}, ["UTC", []], {**weekly, "time_zone": "Invalid/Zone"}, {**weekly, "slots": weekly["slots"] * 2}]:
    request("PUT", publication_schedule, 422, invalid)
assert request("GET", publication_schedule, 200) == weekly
assert request("GET", f"{channels_url}/{second['id']}/publication-schedule", 200) == empty
assert request("PUT", publication_schedule, 200, empty) == empty

schedule_url = f"{channel_url}/collection-schedule"
manual = {"interval_minutes": None}
hourly = {"interval_minutes": 60}
request("GET", schedule_url, 401, authenticated=False)
request("PUT", schedule_url, 401, hourly, authenticated=False)
request("GET", f"{missing_url}/collection-schedule", 404)
request("PUT", f"{missing_url}/collection-schedule", 404, hourly)
assert request("GET", schedule_url, 200) == manual
assert request("PUT", schedule_url, 200, hourly) == hourly
request("PUT", schedule_url, 422, {})
assert request("GET", schedule_url, 200) == hourly
assert request("GET", f"{channels_url}/{second['id']}/collection-schedule", 200) == manual
assert request("PUT", schedule_url, 200, manual) == manual
assert request("GET", schedule_url, 200) == manual

search_schedule = f"{channel_url}/web-search/schedule"
request("GET", search_schedule, 401, authenticated=False)
request("PUT", search_schedule, 401, hourly, authenticated=False)
request("GET", f"{missing_url}/web-search/schedule", 404)
request("PUT", f"{missing_url}/web-search/schedule", 404, hourly)
assert request("GET", search_schedule, 200) == manual
assert request("PUT", search_schedule, 200, hourly) == hourly
request("PUT", search_schedule, 422, {})
assert request("GET", search_schedule, 200) == hourly
assert request("GET", schedule_url, 200) == manual
assert request("GET", f"{channels_url}/{second['id']}/web-search/schedule", 200) == manual
assert request("PUT", search_schedule, 200, manual) == manual

disabled = {"enabled": False}
enabled = {"enabled": True}
for name in ["assessment-settings", "classification-settings", "preparation-settings"]:
    settings = f"{channel_url}/{name}"
    request("GET", settings, 401, authenticated=False)
    request("PUT", settings, 401, enabled, authenticated=False)
    request("PUT", f"{missing_url}/{name}", 404, enabled)
    assert request("GET", settings, 200) == disabled
    assert request("PUT", settings, 200, enabled) == enabled
    request("PUT", settings, 422, {})
    assert request("GET", settings, 200) == enabled
    assert request("GET", f"{channels_url}/{second['id']}/{name}", 200) == disabled
    assert request("PUT", settings, 200, disabled) == disabled

preview_url = f"{channel_url}/events/preview"
selection = {"material_ids": [1, 2]}
request("POST", preview_url, 401, selection, authenticated=False)
request("POST", preview_url, 404, selection)
for invalid in [{}, {"material_ids": [1]}, {"material_ids": [2, 2]}, {"material_ids": [0, 2]}, [[1, 2]]]:
    request("POST", preview_url, 422, invalid)

events_url = f"{channel_url}/events"
request("GET", events_url, 401, authenticated=False)
request("GET", f"{missing_url}/events", 404)
for suffix in ["", "?queue=review", "?queue=unconfirmed&limit=1&before_id=1"]:
    assert request("GET", events_url + suffix, 200) == []
for query in ["queue=invalid", "before_id=0", "limit=101"]:
    request("GET", f"{events_url}?{query}", 400)
for method in ["GET", "POST"]:
    request(method, f"{events_url}/1/evidence", 401, authenticated=False)
    request(method, f"{events_url}/1/evidence", 404)
delivery_url = f"{events_url}/1/delivery"
resolution = {"attempt_id": 1, "outcome": "not_sent"}
publish = {"expected_version": 1, "expected_chat_id": -42, "expected_bot_id": 3}
for method, payload in [("GET", None), ("POST", publish), ("PUT", resolution)]:
    request(method, delivery_url, 401, payload, authenticated=False)
request("GET", delivery_url, 404)
request("POST", delivery_url, 404, publish)
for invalid in [dict(expected_version=1), {**publish, "expected_version": 0},
                {**publish, "expected_bot_id": -1}, {**publish, "expected_chat_id": 100}]:
    request("POST", delivery_url, 422, invalid)
request("PUT", delivery_url, 409, {"attempt_id": 1, "outcome": "not_sent"})
request("PUT", delivery_url, 422, {"attempt_id": 1, "outcome": "sent", "message_id": 0})
request("PUT", delivery_url, 422, {"attempt_id": 1})
draft_url = f"{events_url}/1/draft"
request("GET", draft_url, 401, authenticated=False)
request("POST", draft_url, 401, {"expected_version": 0}, authenticated=False)
request("GET", draft_url, 404)
request("GET", f"{draft_url}?version=0", 400)
request("POST", draft_url, 404, {"expected_version": 0})
for invalid in [{}, [0], {"expected_version": -1}]:
    request("POST", draft_url, 422, invalid)
for url, payload in [(draft_url, {"expected_version": 1, "text": "Edited"}),
                     (f"{draft_url}/review", {"expected_version": 1, "status": "approved"})]:
    request("PUT", url, 401, payload, authenticated=False)
    request("PUT", url, 404, payload)
    request("PUT", url, 422, {**payload, "expected_version": 0})
    request("PUT", url, 422, {})
request("PUT", f"{draft_url}/review", 422, {"expected_version": 1, "status": "published"})
attach_url = f"{events_url}/1/materials/1"
classify_url = f"{channel_url}/materials/1/classify"
request("PUT", attach_url, 401, authenticated=False)
request("POST", classify_url, 401, authenticated=False)
request("PUT", attach_url, 404)
request("POST", classify_url, 404)
batch = {"groups": [[1]]}
request("POST", events_url, 401, batch, authenticated=False)
request("POST", events_url, 404, batch)
request("GET", f"{events_url}/1", 401, authenticated=False)
request("GET", f"{events_url}/1", 404)
for invalid in [{}, {"groups": []}, {"groups": [[1], []]}, {"groups": [[1], [1]]}, [[[1]]]]:
    request("POST", events_url, 422, invalid)

materials_url = f"{channel_url}/materials"
link = {"article_url": "https://example.org/story"}
request("POST", materials_url, 401, link, authenticated=False)
request("POST", f"{missing_url}/materials", 404, link)
request("POST", materials_url, 422, {"article_url": "file:///story"})
request("POST", materials_url, 502, {"article_url": "http://127.0.0.1/article"})
request("GET", materials_url, 401, authenticated=False)
request("GET", f"{materials_url}/1", 401, authenticated=False)
assert request("GET", materials_url, 200) == []
review_query = "?queue=classification_review&limit=5"
request("GET", materials_url + review_query, 401, authenticated=False)
assert request("GET", materials_url + review_query, 200) == []
request("GET", f"{missing_url}/materials{review_query}", 404)
request("GET", materials_url + "?queue=unknown", 400)
request("GET", f"{missing_url}/materials", 404)
request("GET", f"{materials_url}/1/assessment", 401, authenticated=False)
request("GET", f"{materials_url}/1/assessment", 404)
request("POST", f"{materials_url}/1/assessment", 401, authenticated=False)
request("POST", f"{materials_url}/1/assessment", 404)
request("GET", f"{materials_url}/1", 404)
request("GET", f"{materials_url}?limit=101", 400)
settings_url = f"{channel_url}/publication-settings"
missing_settings_url = f"{missing_url}/publication-settings"
default_settings = {"language": "English", "style": "Clear and concise", "max_characters": 1500, "auto_publish": False}
settings = {"language": " Russian ", "style": " Short and factual ", "max_characters": 4096}
saved_settings = {"language": "Russian", "style": "Short and factual", "max_characters": 4096, "auto_publish": False}

request("GET", settings_url, 401, authenticated=False)
request("PUT", settings_url, 401, settings, authenticated=False)
request("GET", missing_settings_url, 404)
request("PUT", missing_settings_url, 404, settings)
assert request("GET", settings_url, 200) == default_settings
request("PUT", settings_url, 422, {**settings, "max_characters": 4097})
request("PUT", settings_url, 422, {**settings, "auto_publish": "true"})
assert request("GET", settings_url, 200) == default_settings
assert request("PUT", settings_url, 200, settings) == saved_settings
automatic = {**saved_settings, "auto_publish": True}
assert request("PUT", settings_url, 200, {**settings, "auto_publish": True}) == automatic
assert request("GET", settings_url, 200) == automatic
assert request("PUT", settings_url, 200, settings) == automatic
assert request("PUT", settings_url, 200, {**settings, "auto_publish": None}) == automatic
assert request("GET", f"{channels_url}/{second['id']}/publication-settings", 200) == default_settings
assert request("PUT", settings_url, 200, {**settings, "auto_publish": False}) == saved_settings

changes = {"name": " Research ", "topic": " Astronomy "}
updated = {"id": first["id"], "name": "Research", "topic": "Astronomy"}

request("GET", channel_url, 401, authenticated=False)
request("PUT", channel_url, 401, changes, authenticated=False)
request("GET", missing_url, 404)
request("PUT", missing_url, 404, changes)
request("PUT", channel_url, 422, {"name": "New name", "topic": ""})
assert request("GET", channel_url, 200) == first, "Expected original settings after the rejected update"
assert request("PUT", channel_url, 200, changes) == updated
assert request("GET", channel_url, 200) == updated
assert request("GET", channels_url, 200) == [updated, second], "Expected only the selected channel to change"
assert request("GET", settings_url, 200) == saved_settings

policy_url = f"{channel_url}/evidence-policy"
default_policy = {"mode": "primary_or_corroborated"}
strict_policy = {"mode": "two_independent_sources"}
score_policy = {"mode": "minimum_score", "percent": 80}
request("GET", policy_url, 401, authenticated=False)
request("PUT", policy_url, 401, score_policy, authenticated=False)
request("GET", f"{missing_url}/evidence-policy", 404)
request("PUT", f"{missing_url}/evidence-policy", 404, strict_policy)
assert request("GET", policy_url, 200) == default_policy
for policy in [score_policy, strict_policy, default_policy, score_policy]:
    assert request("PUT", policy_url, 200, policy) == policy
    assert request("GET", policy_url, 200) == policy
request("PUT", policy_url, 422, {"mode": "minimum_score", "percent": 101})
assert request("GET", f"{channels_url}/{second['id']}/evidence-policy", 200) == default_policy
assert request("GET", settings_url, 200) == saved_settings
assert request("PUT", settings_url, 200, automatic) == automatic
assert request("GET", policy_url, 200) == score_policy

feeds = f"{channel_url}/rss-sources"
other_feeds = f"{channels_url}/{second['id']}/rss-sources"
feed = {"url": "https://example.org/feed.xml"}
request("GET", feeds, 401, authenticated=False)
request("POST", feeds, 401, feed, authenticated=False)
request("GET", f"{missing_url}/rss-sources", 404)
request("POST", f"{missing_url}/rss-sources", 404, feed)
assert request("GET", feeds, 200) == []
request("POST", feeds, 422, {"url": "/feed"})
request("POST", feeds, 422, [feed["url"]])
source = request("POST", feeds, 201, {"url": "https://EXAMPLE.org:443/feed.xml#top"})
assert source["url"] == feed["url"] and source["authoritative"] is False
request("POST", feeds, 409, feed)
other_source = request("POST", other_feeds, 201, {**feed, "authoritative": True})
assert other_source["authoritative"] is True
assert request("GET", feeds, 200) == [source]
subscription = f"{feeds}/{source['id']}"
authority = f"{subscription}/authority"
trusted = {"authoritative": True}
request("PUT", authority, 401, trusted, authenticated=False)
request("PUT", f"{other_feeds}/{source['id']}/authority", 404, trusted)
for invalid in [{}, [True], {"authoritative": None}, {"authoritative": "yes"}]:
    request("PUT", authority, 422, invalid)
assert request("PUT", authority, 200, trusted) == {**source, **trusted}
assert request("GET", feeds, 200) == [{**source, **trusted}]
assert request("PUT", authority, 200, {"authoritative": False}) == source
request("GET", f"{subscription}/entries", 401, authenticated=False)
request("GET", f"{other_feeds}/{source['id']}/entries", 404)
request("POST", f"{subscription}/entries", 401, authenticated=False)
request("POST", f"{other_feeds}/{source['id']}/entries", 404)
private_source = request("POST", feeds, 201, {"url": "http://127.0.0.1/feed"})
request("GET", f"{feeds}/{private_source['id']}/entries", 502)
request("POST", f"{feeds}/{private_source['id']}/entries", 502)
request("DELETE", f"{feeds}/{private_source['id']}", 204)
request("DELETE", subscription, 401, authenticated=False)
request("DELETE", f"{other_feeds}/{source['id']}", 404)
request("DELETE", subscription, 204)
request("DELETE", subscription, 404)
assert request("GET", feeds, 200) == []
assert request("GET", other_feeds, 200) == [other_source]
PY
}

expect_owner_sessions() {
    auth_endpoint=api/v1/auth/session
    expect_status "$auth_endpoint" 401
    cookie=$(open_owner_session)
    [ -n "$cookie" ]
    expect_status "$auth_endpoint" 204 --cookie "$cookie"
    expect_channels "$cookie"
    expect_status "$auth_endpoint" 204 --cookie "$cookie" --request DELETE
    expect_status "$auth_endpoint" 401 --cookie "$cookie"

    sleep 1
    cookie=$(open_owner_session)
    [ -n "$cookie" ]
    expect_status "$auth_endpoint" 204 --cookie "$cookie"
    printf '%s\n' 'rotated test passphrase' | compose run --rm -T --no-deps app set-owner-password
    expect_status "$auth_endpoint" 401 --cookie "$cookie"
}

expect_publication_settings_upgrade() {
    database_query "ALTER TABLE izvod.materials DROP COLUMN matching_event_ids;
        INSERT INTO izvod.materials (channel_id, article_url, url_digest, classification_review_required)
        SELECT min(id), 'https://example.org/old-review', sha256(convert_to('https://example.org/old-review', 'UTF8')),
            true FROM izvod.channels;
        UPDATE public._izvod_migrations SET checksum = decode(
            '5f3020b0f06c3fb08c53ae7694f422a7b4ddbe4fc113e0a682698af53088256162ab2b87a18f6a30c20cb70b25a91880',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true "SELECT classification_review_required AND cardinality(matching_event_ids) = 0
        FROM izvod.materials WHERE article_url = 'https://example.org/old-review'"

    database_query "ALTER TABLE izvod.channels DROP COLUMN auto_prepare;
        ALTER TABLE izvod.events DROP COLUMN preparation_available_at, DROP COLUMN evidence_material_count;
        UPDATE public._izvod_migrations SET checksum = decode(
            '06164919d01cd11be136178ddcebb269f5272a15e45620542692270ba129dddc1c7810974a6f2718eb3680e45c79ac09',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT bool_and(NOT auto_prepare) FROM izvod.channels'

    database_query "ALTER TABLE izvod.channels DROP COLUMN publication_time_zone,
        DROP COLUMN publication_slots, DROP COLUMN publication_checked_at;
        ALTER TABLE izvod.telegram_deliveries DROP COLUMN scheduled_local_minute;
        UPDATE public._izvod_migrations SET checksum = decode(
            '285929e4384acfbb7e37bb0b507b96f29b3a9c5f345da0d0ddf070824abc8fa4a07975a36e272c553bc2ad288dd8582c',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true "SELECT bool_and(publication_time_zone = 'UTC' AND publication_slots = '[]'::jsonb)
        FROM izvod.channels"

    database_query "DROP TABLE izvod.telegram_deliveries;
        UPDATE public._izvod_migrations SET checksum = decode(
            'b2dd0e465ec5c7cc747cdcd73c71a11bf11051e88d24c36dfb39c512fe19412d0720eba47f04698eefbb9d2b26aa6ca7',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT NOT EXISTS (SELECT FROM izvod.telegram_deliveries)'

    database_query "ALTER TABLE izvod.channels DROP COLUMN telegram_destination;
        UPDATE public._izvod_migrations SET checksum = decode(
            'd79452108f97717f2b9fceddf7a9a7a6ddb35f857f0175a7f8c7084a31019a7492d001279eb1ffdef7671c1d255f2481',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT bool_and(telegram_destination IS NULL) FROM izvod.channels'

    database_query "ALTER TABLE izvod.event_drafts DROP COLUMN owner_approved;
        UPDATE public._izvod_migrations SET checksum = decode(
            '4dedf35139c21a0084b5c4b829fe8ed90ff6313f2469acb3d34622cdb98574f0289c36a783c708c4bf5f6b5bdb94e3a3',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true "SELECT EXISTS (SELECT FROM information_schema.columns WHERE table_schema = 'izvod'
        AND table_name = 'event_drafts' AND column_name = 'owner_approved')"

    database_query "DROP TABLE izvod.telegram_deliveries, izvod.event_drafts;
        UPDATE public._izvod_migrations SET checksum = decode(
            '8cad3f2bdd3a046474cb5dfb00edefe106b98c193f7aa8701e4d15c619ec2d7c1eaed92175a03fed5abb8c94cdf84e68',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT NOT EXISTS (SELECT FROM izvod.event_drafts)'

    database_query "ALTER TABLE izvod.rss_sources DROP COLUMN authoritative;
        ALTER TABLE izvod.material_feeds DROP COLUMN matches_saved_content;
        WITH legacy AS (
            INSERT INTO izvod.materials (channel_id, article_url, url_digest, title)
            SELECT channel_id, 'https://example.org/legacy', sha256(convert_to('https://example.org/legacy', 'UTF8')),
                'Legacy report' FROM izvod.rss_sources ORDER BY id LIMIT 1 RETURNING id, channel_id
        )
        INSERT INTO izvod.material_feeds (material_id, feed_url)
        SELECT legacy.id, s.url FROM legacy JOIN izvod.rss_sources s ON s.channel_id = legacy.channel_id;
        UPDATE public._izvod_migrations SET checksum = decode(
            '77ac4d06644ee90f2ff8c613e90f91b1c1677a96f48636f0635a3add8ab20373adabaf9fd8c668a1bc3953de93cbc86f',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT bool_and(NOT authoritative) FROM izvod.rss_sources'
    database_true 'SELECT bool_and(NOT matches_saved_content) FROM izvod.material_feeds'

    database_query "ALTER TABLE izvod.events DROP COLUMN evidence;
        UPDATE public._izvod_migrations SET checksum = decode(
            'd31cdcdd0bf4f8922d444d39b2dbc0835b237e81f81dfae360d3d143ea8e1a67df63ea4d5dc4782f189ee6f8ebd6cdb5',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true "SELECT EXISTS (SELECT FROM information_schema.columns WHERE table_schema = 'izvod'
        AND table_name = 'events' AND column_name = 'evidence')"

    database_query "ALTER TABLE izvod.channels DROP COLUMN auto_classify;
        ALTER TABLE izvod.materials DROP COLUMN matching_event_ids, DROP COLUMN classification_available_at,
            DROP COLUMN classification_review_required;
        UPDATE public._izvod_migrations SET checksum = decode(
            '6ada941a199fde80b28bd7ab3df03d43588b412e10da99dde73776afb21248049c3cfad59f25070f31a2b180a7d597f6',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT bool_and(NOT auto_classify) FROM izvod.channels'
    database_true "SELECT to_regclass('izvod.pending_material_classifications') IS NOT NULL"

    database_query "ALTER TABLE izvod.materials DROP COLUMN event_id;
        DROP TABLE izvod.telegram_deliveries, izvod.event_drafts, izvod.events;
        INSERT INTO izvod.materials (channel_id, article_url, url_digest)
        SELECT min(id), 'https://example.org/pre-events', sha256(convert_to('https://example.org/pre-events', 'UTF8'))
        FROM izvod.channels;
        UPDATE public._izvod_migrations SET checksum = decode(
            '89f0f619fc7abbf6737c8a19367c4b73117d94f6fd9aa142e75272e2c5151989b4f6fd5f1be27d39d6892f277c0777fa',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true "SELECT event_id IS NULL FROM izvod.materials WHERE article_url = 'https://example.org/pre-events'"
    database_true 'SELECT NOT EXISTS (SELECT FROM izvod.events)'

    database_query "ALTER TABLE izvod.channels DROP COLUMN auto_assess;
        ALTER TABLE izvod.materials DROP COLUMN assessment_available_at;
        DROP INDEX izvod.pending_material_assessments;
        UPDATE public._izvod_migrations SET checksum = decode(
            'f9d5aa7d5468334850f1ea3b06820b380b95038418e170d95b9cc268395b57077b9e4e850129347a26b2b121804992cc',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT bool_and(NOT auto_assess) FROM izvod.channels'
    database_true "SELECT to_regclass('izvod.pending_material_assessments') IS NOT NULL"

    database_query "ALTER TABLE izvod.materials DROP COLUMN assessment;
        INSERT INTO izvod.materials (channel_id, article_url, url_digest)
        SELECT min(id), 'https://example.org/baseline', sha256(convert_to('https://example.org/baseline', 'UTF8'))
        FROM izvod.channels;
        UPDATE public._izvod_migrations SET checksum = decode(
            'b4a956d4d0a512a5b16a956dee41c5ff5411411727c42bc3bf033508c7cc1ad547f7a2ec12e11771dca572e2db45bef0',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true "SELECT assessment IS NULL FROM izvod.materials WHERE article_url = 'https://example.org/baseline'"

    database_query "DROP TABLE izvod.model_settings;
        UPDATE public._izvod_migrations SET checksum = decode(
            'ff8288debcddf749ba016a4f13256f98dee399a8dbbba672162750118c82adac00838f725ede9a84ac0c55811c1ce673',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT NOT EXISTS (SELECT FROM izvod.model_settings)'

    database_query "ALTER TABLE izvod.channels DROP COLUMN search_interval_minutes,
        DROP COLUMN search_last_attempt_at, DROP COLUMN search_lease_until;
        UPDATE public._izvod_migrations SET checksum = decode(
            '18513e51179f20b3f8b954cff3400476c05be80218f3a926f76794e3d5f2cb58c8b455f2c9d78d486ac8bf4882c86d71',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT bool_and(search_interval_minutes IS NULL) FROM izvod.channels'

    database_query "DROP TABLE izvod.integration_credentials;
        UPDATE public._izvod_migrations SET checksum = decode(
            '788d58f57fc35f8251ae08320ad8d167662fd53ec6ad8c51e9cd71bd50e760eb4ce19561280f283ea5c1b7a8f0624793',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT NOT EXISTS (SELECT FROM izvod.integration_credentials)'

    database_query "ALTER TABLE izvod.rss_sources DROP COLUMN last_attempt_at, DROP COLUMN lease_until;
        UPDATE public._izvod_migrations SET checksum = decode(
            'c74a069dda15631bc29725c2ceb9c8426d109962cc2740bff39edd89d73ba2f62b00feab56a9e541dcf78a2cd335f6b9',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT bool_and(last_attempt_at IS NULL AND lease_until IS NULL) FROM izvod.rss_sources'

    database_query "ALTER TABLE izvod.channels DROP COLUMN collection_interval_minutes;
        UPDATE public._izvod_migrations SET checksum = decode(
            '88424555b6745daddc966690293bcd7eaef583732c5d62aabd855fc5460c921ed0ac9a2487bc80666c269ded4e751c86',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT bool_and(collection_interval_minutes IS NULL) FROM izvod.channels'

    # Restore the last baseline before collected materials and retain the existing subscriptions.
    sources_query='SELECT id, channel_id, url FROM izvod.rss_sources ORDER BY id'
    previous_sources=$(database_query "$sources_query")
    database_query "DROP TABLE izvod.material_feeds, izvod.materials;
        UPDATE public._izvod_migrations SET checksum = decode(
            'bb4cebc7a9c1516cd817bf8ee831d430b3b16545f26d6a19e3d37273950d4a91b9f99d735c7345eada77b44bfc3e0b54',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    [ "$(database_query "$sources_query")" = "$previous_sources" ]
    database_true 'SELECT NOT EXISTS (SELECT FROM izvod.materials)'

    # Restore the schema from 3fcaf45 and verify that existing channels start with empty RSS lists.
    database_query "DROP TABLE izvod.rss_sources;
        UPDATE public._izvod_migrations SET checksum = decode(
            '348e93a9fba4d2e3fdc71b857227bd1a3c6c6d241ae4371b0a4caed34965877d2730a36a1420b430a604df47a5f45f81',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    database_true 'SELECT NOT EXISTS (SELECT FROM izvod.rss_sources)'

    preferences_query='SELECT id, post_language, post_style, post_max_characters, auto_publish FROM izvod.channels'
    previous_preferences=$(database_query "$preferences_query ORDER BY id")
    # Restore the schema from 78d8376, including channels with automatic publishing enabled.
    database_query "ALTER TABLE izvod.channels DROP COLUMN minimum_evidence_score, DROP COLUMN evidence_mode;
        UPDATE public._izvod_migrations SET checksum = decode(
            '4e625f2c4514be97f0e52caa0bcf728f2f60aa9b4dc4d6c66d9f3ebb54f1ed9912a96c1e763dc2188983cc47fcd7d052',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    [ "$(database_query "$preferences_query ORDER BY id")" = "$previous_preferences" ]
    database_true "SELECT bool_and(evidence_mode = 'primary_or_corroborated'
        AND minimum_evidence_score IS NULL) FROM izvod.channels"

    format_query='SELECT id, post_language, post_style, post_max_characters FROM izvod.channels ORDER BY id'
    previous_formats=$(database_query "$format_query")
    # Restore the schema from c5531be and verify that existing channels retain their post formats.
    database_query "ALTER TABLE izvod.channels DROP COLUMN auto_publish,
        DROP COLUMN minimum_evidence_score, DROP COLUMN evidence_mode;
        UPDATE public._izvod_migrations SET checksum = decode(
            '09d73af4029449b0c30f62f44fcc9698bde0fc1b1688ffb78e627478414348a8fd16e913f386d22ae9ea5611bbb113a5',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    [ "$(database_query "$format_query")" = "$previous_formats" ]
    database_true 'SELECT bool_and(NOT auto_publish) FROM izvod.channels'

    channels_query='SELECT id, name, topic FROM izvod.channels ORDER BY id'
    previous_channels=$(database_query "$channels_query")
    # Restore the initial schema recorded by Izvod commit 0d914c0 in this test database.
    database_query "ALTER TABLE izvod.channels
        DROP COLUMN post_language, DROP COLUMN post_style, DROP COLUMN post_max_characters, DROP COLUMN auto_publish,
        DROP COLUMN minimum_evidence_score, DROP COLUMN evidence_mode;
        UPDATE public._izvod_migrations SET checksum = decode(
            '520fd08c832c6b7f58c7e65678ec3f5e8a0c5a842931dde35df3e849a590f4bc557d2a33269bf256e61c799bee90b34d',
            'hex') WHERE version = 1 AND success"
    compose run --rm -T --no-deps app migrate
    [ "$(database_query "$channels_query")" = "$previous_channels" ]
    database_true "SELECT bool_and(post_language = 'English' AND post_style = 'Clear and concise'
        AND post_max_characters = 1500) FROM izvod.channels"
}

legacy_database_is_ready() {
    compose exec -T db pg_isready -q -h 127.0.0.1 -U izvod -d izvod &&
        database_true 'SELECT rolsuper FROM pg_roles WHERE rolname = current_user'
}

expect_scheduled_retry() {
    database_query "WITH channel AS (
        INSERT INTO izvod.channels (name, topic, collection_interval_minutes) VALUES ('Retry', 'News', 60) RETURNING id)
        INSERT INTO izvod.rss_sources (channel_id, url, lease_until)
        SELECT id, 'http://127.0.0.1/retry', now() - interval '1 second' FROM channel"
    retry_source="FROM izvod.rss_sources WHERE url = 'http://127.0.0.1/retry'"
    wait_for 'The server did not reclaim the expired RSS attempt.' database_true \
        "SELECT last_attempt_at IS NOT NULL AND lease_until IS NULL $retry_source"
    database_query "UPDATE izvod.rss_sources SET last_attempt_at = now() - interval '61 minutes'
        WHERE url = 'http://127.0.0.1/retry'"
    wait_for 'The server did not retry the failed feed after its interval.' database_true \
        "SELECT last_attempt_at > now() - interval '1 minute' $retry_source"
    database_query "DELETE FROM izvod.channels WHERE name = 'Retry'"
}

expect_legacy_role_upgrade() {
    compose down --volumes
    export COMPOSE_PROJECT_NAME="$COMPOSE_PROJECT_NAME-legacy"
    compose --file "$project_root/back/scripts/fixtures/legacy-postgres.yaml" up --detach db
    wait_for 'The legacy database did not start with a superuser.' legacy_database_is_ready
    legacy_session_token=$(printf '%064d' 0)
    compose exec -T db psql -w -X -U izvod -d izvod -v ON_ERROR_STOP=1 \
        --set="owner_password_hash=$1" --set="session_token=$legacy_session_token" \
        < "$project_root/back/scripts/fixtures/pre-channels.sql"
    checksum_query="SELECT encode(checksum, 'hex') FROM public._izvod_migrations WHERE version = 1 AND success"
    legacy_checksum=$(database_query "$checksum_query")
    [ -n "$legacy_checksum" ]

    make -C "$project_root" restrict-db-role
    database_true 'SELECT NOT rolsuper FROM pg_roles WHERE rolname = current_user'
    compose up --no-build --wait --wait-timeout 90 app
    host_address=$(compose port app 3000)
    updated_checksum=$(database_query "$checksum_query")
    [ -n "$updated_checksum" ]
    [ "$updated_checksum" != "$legacy_checksum" ]
    [ "$(database_query 'SELECT password_hash FROM izvod.owner_credentials')" = "$1" ]
    legacy_cookie="__Host-izvod_session=$legacy_session_token"
    expect_status api/v1/auth/session 204 --cookie "$legacy_cookie"
    expect_channels "$legacy_cookie"
    compose run --rm -T --no-deps app migrate
    expect_status api/v1/auth/session 204 --cookie "$legacy_cookie"
}

expect_clean_stop() {
    compose stop --timeout 3 app
    exit_code=$(docker inspect --format '{{.State.ExitCode}}' "$(compose ps -aq app)")
    if [ "$exit_code" != 0 ]; then
        printf 'Expected clean shutdown, got exit code %s.\n' "$exit_code" >&2
        exit 1
    fi
}

expect_clean_stop_during_migration() {
    compose exec -T -e PGAPPNAME=izvod_test_migration_lock db psql -w -X -U izvod -d izvod -v ON_ERROR_STOP=1 \
        -c 'BEGIN; LOCK TABLE public._izvod_migrations IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(60);' \
        >/dev/null 2>&1 &
    lock_client=$!

    wait_for 'The test could not lock the migrations table.' database_true \
        "SELECT EXISTS (SELECT FROM pg_locks l JOIN pg_stat_activity a ON a.pid = l.pid
         WHERE a.application_name = 'izvod_test_migration_lock' AND l.granted
         AND l.relation = 'public._izvod_migrations'::regclass AND l.mode = 'AccessExclusiveLock')"
    compose start app
    wait_for 'The server did not wait for the migration lock.' database_true \
        "SELECT EXISTS (SELECT FROM pg_stat_activity WHERE application_name = 'izvod' AND wait_event_type = 'Lock')"
    expect_clean_stop

    database_query "SELECT pg_cancel_backend(pid) FROM pg_stat_activity
        WHERE application_name = 'izvod_test_migration_lock'" >/dev/null
    wait "$lock_client" || true
}

trap cleanup EXIT
trap 'exit 1' INT TERM

compose up --build --wait --wait-timeout 90
host_address=$(compose port app 3000)
case "$host_address" in
    127.0.0.1:*) ;;
    *) printf 'Expected HTTP port on loopback, got %s\n' "$host_address" >&2; exit 1 ;;
esac
expect_status health 200
expect_status ready 200
expect_status api/v1/missing 404
expect_status assets/missing.js 404
python3 -I - "$host_address" <<'PYTHON'
import re
import sys
from urllib.request import urlopen

base = f"http://{sys.argv[1]}"
with urlopen(base, timeout=5) as page:
    assert page.headers.get_content_type() == "text/html"
    index = page.read().decode()
for extension in ["js", "css"]:
    asset = re.search(rf'"/assets/([^"/]+\.{extension})"', index)
    assert asset, f"Missing {extension} entry in the dashboard"
    with urlopen(f"{base}/assets/{asset[1]}", timeout=5) as response:
        assert response.headers.get_content_type() != "text/html" and response.read(1)
PYTHON

database_true "SELECT to_regnamespace('izvod') IS NOT NULL
    AND EXISTS (SELECT FROM public._izvod_migrations WHERE version = 1 AND success)"
database_true 'SELECT NOT rolsuper AND NOT rolcreatedb AND NOT rolcreaterole FROM pg_roles WHERE rolname = current_user'
expect_owner_password_setup
expect_owner_sessions
expect_publication_settings_upgrade
expect_scheduled_retry
compose exec -T app sh -ec '
    PGPASSFILE=$(mktemp)
    export PGPASSFILE
    trap '\''rm -f "$PGPASSFILE"'\'' EXIT
    printf "%s:5432:%s:%s:%s\n" "$PG_HOST" "$PG_DB" "$PG_USER" "$PG_PASS" > "$PGPASSFILE"
    unset PG_PASS PGPASSWORD
    izvod-server migrate
'

compose stop db
expect_status health 200
expect_status ready 503

compose start db
wait_for 'Readiness did not recover after PostgreSQL restarted.' is_ready

expect_clean_stop
db_address=$(compose port db 5432)
(
    cd "$project_root/back"
    export PG_HOST=127.0.0.1 PGPORT="${db_address##*:}" PG_DB=izvod PG_USER=izvod PG_PASS="$POSTGRES_PASSWORD"
    cargo test --locked -p izvod-adapters --lib postgres:: -- --ignored
    cargo test --locked -p izvod-server scheduled_workers_collect_a_due_subscription_once -- --ignored
    cargo test --locked -p izvod-server scheduled_search_uses_the_channel_topic_once -- --ignored
    cargo test --locked -p izvod-server assesses_pending_materials -- --ignored
    cargo test --locked -p izvod-server classifies_eligible_materials -- --ignored
    cargo test --locked -p izvod-server prepares_first_event_drafts_in_the_background -- --ignored
    cargo test --locked -p izvod-adapters --lib reviews_first_draft_from_an_article_link -- --ignored
)
expect_clean_stop_during_migration

export COMPOSE_FILE="$project_root/compose.yaml"
export COMPOSE_DISABLE_ENV_FILE=1
legacy_password_hash=$(database_query 'SELECT password_hash FROM izvod.owner_credentials')
env -u POSTGRES_PASSWORD make -C "$project_root" logs >/dev/null
env -u POSTGRES_PASSWORD make -C "$project_root" down
expect_legacy_role_upgrade "$legacy_password_hash"
printf 'Runtime integration checks passed.\n'
