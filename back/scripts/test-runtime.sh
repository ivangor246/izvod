#!/bin/sh
set -eu

project_root=$(CDPATH='' cd "$(dirname "$0")/../.." && pwd)

export COMPOSE_PROJECT_NAME="izvod-runtime-$(date +%s)-$$"
unset POSTGRES_DB POSTGRES_USER
export POSTGRES_PASSWORD='runtime+@?pass&word'
export IZVOD_PORT=0

compose() {
    docker compose --env-file /dev/null --file "$project_root/compose.yaml" "$@"
}

cleanup() {
    result=$?
    if [ "$result" -ne 0 ]; then
        compose logs --tail=50 || true
    fi
    compose down --volumes --rmi local || result=1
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

channel_response() {
    channel_cookie=$1
    shift
    curl --noproxy '*' --silent --show-error --max-time 5 --write-out '\n%{http_code}' \
        --cookie "$channel_cookie" "$@" "http://$host_address/api/v1/channels"
}

expect_channels() {
    expect_status api/v1/channels 401
    expect_status api/v1/channels 401 --header 'Content-Type: application/json' \
        --data '{"name":"News","topic":"Science"}'
    expect_status api/v1/channels 422 --cookie "$1" --header 'Content-Type: application/json' \
        --data '{"name":" ","topic":"Science"}'
    expect_status api/v1/channels 422 --cookie "$1" --header 'Content-Type: application/json' \
        --data '["News","Science"]'
    expect_status api/v1/channels 422 --cookie "$1" --header 'Content-Type: application/json' \
        --data '{"name":"News","topic":"Science\u0000"}'

    first_channel=$(channel_response "$1" --header 'Content-Type: application/json' \
        --data '{"name":" News ","topic":" Science "}')
    second_channel=$(channel_response "$1" --header 'Content-Type: application/json' \
        --data '{"name":"Reviews","topic":"Books"}')
    channel_list=$(channel_response "$1")
    python3 -I - "$first_channel" "$second_channel" "$channel_list" <<'PY'
import json
import sys

def read_response(response, expected_status):
    body, status = response.rsplit("\n", 1)
    assert status == expected_status, f"Expected HTTP {expected_status}, got {status}"
    return json.loads(body)

first = read_response(sys.argv[1], "201")
second = read_response(sys.argv[2], "201")
assert type(first["id"]) is int and type(second["id"]) is int, "Expected integer channel IDs"
assert 0 < first["id"] < second["id"], "Expected distinct ascending channel IDs"
assert first == {"id": first["id"], "name": "News", "topic": "Science"}
assert second == {"id": second["id"], "name": "Reviews", "topic": "Books"}
assert read_response(sys.argv[3], "200") == [first, second], "Expected both created channels in ID order"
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

legacy_database_is_ready() {
    compose exec -T db pg_isready -q -h 127.0.0.1 -U izvod -d izvod &&
        database_true 'SELECT rolsuper FROM pg_roles WHERE rolname = current_user'
}

expect_legacy_role_upgrade() {
    compose down --volumes --rmi local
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
    compose up --build --wait --wait-timeout 90 app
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

database_true "SELECT to_regnamespace('izvod') IS NOT NULL
    AND EXISTS (SELECT FROM public._izvod_migrations WHERE version = 1 AND success)"
database_true 'SELECT NOT rolsuper AND NOT rolcreatedb AND NOT rolcreaterole FROM pg_roles WHERE rolname = current_user'
expect_owner_password_setup
expect_owner_sessions
compose run --rm -T --no-deps app migrate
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
expect_clean_stop_during_migration

export COMPOSE_FILE="$project_root/compose.yaml"
export COMPOSE_DISABLE_ENV_FILE=1
legacy_password_hash=$(database_query 'SELECT password_hash FROM izvod.owner_credentials')
env -u POSTGRES_PASSWORD make -C "$project_root" logs >/dev/null
env -u POSTGRES_PASSWORD make -C "$project_root" down
expect_legacy_role_upgrade "$legacy_password_hash"
printf 'Runtime integration checks passed.\n'
