.DEFAULT_GOAL := help

CARGO ?= cargo

.PHONY: help build format format-check lint typecheck test check up down logs migrate test-integration

help:
	@printf '%s\n' \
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
		'make test-integration  Test the application against PostgreSQL in isolated containers'

build:
	$(CARGO) build --workspace --locked

format:
	$(CARGO) fmt --all

format-check:
	$(CARGO) fmt --all -- --check

lint:
	$(CARGO) clippy --workspace --all-targets --all-features --locked -- -D warnings

typecheck:
	$(CARGO) check --workspace --all-targets --all-features --locked

test:
	$(CARGO) test --workspace --all-features --locked

check: format-check lint test

up:
	docker compose up --build --detach --wait

down:
	docker compose down

logs:
	docker compose logs --tail=100

migrate:
	docker compose run --build --rm -T app migrate

test-integration:
	sh scripts/test-runtime.sh
