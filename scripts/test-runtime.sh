#!/bin/sh
set -eu

export COMPOSE_PROJECT_NAME="izvod-runtime-$(date +%s)-$$"
export POSTGRES_DB="izvod_runtime"
export POSTGRES_USER="izvod_runtime_owner"
export POSTGRES_PASSWORD="runtime-test-only"
export IZVOD_PORT=0

compose() {
    docker compose --env-file /dev/null --file compose.yaml "$@"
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
    compose exec -T app curl --silent --show-error --max-time 5 \
        --output /dev/null --write-out '%{http_code}' "http://127.0.0.1:3000/$1"
}

expect_status() {
    actual=$(status "$1")
    if [ "$actual" != "$2" ]; then
        printf 'Expected /%s to return %s, got %s\n' "$1" "$2" "$actual" >&2
        exit 1
    fi
}

trap cleanup EXIT
trap 'exit 1' INT TERM

compose up --build --wait --wait-timeout 90
expect_status health 200
expect_status ready 200

migration=$(compose exec -T db psql -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At -v ON_ERROR_STOP=1 \
    -c "SELECT to_regnamespace('izvod') IS NOT NULL
        AND EXISTS (SELECT FROM public._sqlx_migrations WHERE version = 1 AND success)")
test "$migration" = t
compose run --rm -T --no-deps app migrate

compose stop db
expect_status health 200
expect_status ready 503

compose start db
attempt=1
until [ "$(status ready)" = 200 ]; do
    if [ "$attempt" -eq 20 ]; then
        printf 'Readiness did not recover after PostgreSQL restarted.\n' >&2
        exit 1
    fi
    attempt=$((attempt + 1))
    sleep 1
done

compose stop app
exit_code=$(docker inspect --format '{{.State.ExitCode}}' "$(compose ps -aq app)")
test "$exit_code" = 0
printf 'Runtime integration checks passed.\n'
