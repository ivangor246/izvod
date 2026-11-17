.DEFAULT_GOAL := help

CARGO ?= cargo

.PHONY: help build format format-check lint typecheck test check

help:
	@printf '%s\n' \
		'make build         Build the Rust workspace' \
		'make format        Format Rust code' \
		'make format-check  Check Rust formatting' \
		'make lint          Run Clippy with warnings treated as errors' \
		'make typecheck     Check that all Rust targets compile' \
		'make test          Run Rust tests and doctests' \
		'make check         Check formatting, run Clippy, and run tests'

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
