.DEFAULT_GOAL := help

CARGO ?= cargo

# Compose expands the password for these operations without starting containers.
COMPOSE_MAINTENANCE := POSTGRES_PASSWORD=unused docker compose

.PHONY: help build format format-check lint typecheck test check up down logs migrate \
	set-owner-password restrict-db-role test-integration install-front dev-front build-front test-front setup-browser

help:
	@printf '%s\n' \
		'make install-front Install locked dashboard dependencies' \
		'make dev-front     Run the dashboard development server' \
		'make build-front   Type-check and bundle the dashboard' \
		'make setup-browser Install Chromium for dashboard tests' \
		'make test-front    Run the dashboard browser tests' \
		'make build         Build the Rust workspace' \
		'make format        Format Rust code' \
		'make format-check  Check Rust formatting' \
		'make lint          Run Clippy with warnings treated as errors' \
		'make typecheck     Check that all Rust targets compile' \
		'make test          Run Rust tests and doctests' \
		'make check         Check formatting, run Clippy, and run tests' \
		'make up            Start the application and PostgreSQL with Docker Compose' \
		'make down          Stop the Docker Compose stack and keep its data' \
		'make logs          Show recent Docker Compose logs' \
		'make migrate       Apply database migrations in Docker Compose' \
		'make set-owner-password  Set or replace the owner password' \
		'make restrict-db-role  Convert the application role on an existing Izvod database' \
		'make test-integration  Test the application against PostgreSQL in isolated containers'

build:
	cd back && $(CARGO) build --workspace --locked

format:
	cd back && $(CARGO) fmt --all

format-check:
	cd back && $(CARGO) fmt --all -- --check

lint:
	cd back && $(CARGO) clippy --workspace --all-targets --all-features --locked -- -D warnings

typecheck:
	cd back && $(CARGO) check --workspace --all-targets --all-features --locked

test:
	cd back && $(CARGO) test --workspace --all-features --locked

check: format-check lint test

up:
	docker compose up --build --detach --wait

down:
	$(COMPOSE_MAINTENANCE) down

logs:
	$(COMPOSE_MAINTENANCE) logs --tail=100

migrate:
	docker compose run --build --rm -T app migrate

set-owner-password:
	docker compose run --build --rm app set-owner-password

restrict-db-role:
	sh back/scripts/restrict-db-role.sh

test-integration:
	sh back/scripts/test-runtime.sh

install-front:
	cd front && npm ci

dev-front:
	cd front && npm run dev

build-front:
	cd front && npm run build

setup-browser:
	cd front && npx --no-install playwright install chromium --only-shell

test-front:
	cd front && npm test
