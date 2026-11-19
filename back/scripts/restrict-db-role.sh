#!/bin/sh
set -eu

project_root=$(CDPATH='' cd "$(dirname "$0")/../.." && pwd)
cd "$project_root"

docker compose stop app
docker compose up -d db
docker compose exec -T db sh -ec '
    for attempt in 1 2 3 4 5 6 7 8 9 10; do
        if pg_isready -q -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"; then
            exec psql -w -X -U "$POSTGRES_USER" -d "$POSTGRES_DB" \
                -f /docker-entrypoint-initdb.d/10-restrict-app-role.sql
        fi
        sleep 1
    done
    printf "PostgreSQL did not start in time.\n" >&2
    exit 1
'
