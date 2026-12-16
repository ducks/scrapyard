SHELL := /bin/bash
.DEFAULT_GOAL := help
.PHONY: help setup format lint test check build clean release-check release seed demo serve bench screenshots
help:
	@echo 'Scrapyard: setup format lint test check build clean release-check release seed demo serve bench screenshots'
setup:
	@command -v cargo rustc python3 cc git >/dev/null
	@python3 -c 'import tomllib'
	cargo fmt --version
	cargo clippy --version
format:
	cargo fmt --all
lint:
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings
test:
	cargo test --locked
	python3 scripts/smoke.py target/debug/scrapyard
	python3 -m unittest discover -s tests -p 'test_*.py'
check: lint test
build:
	cargo build --locked --release
clean:
	python3 scripts/maintenance.py clean
release-check: check build
	python3 scripts/maintenance.py check
release: release-check
	python3 scripts/maintenance.py release
seed:
	cargo run --locked -- --db demo.sqlite3 import data/demo.json
demo: seed
	cargo run --locked -- --db demo.sqlite3 build plan --budget 400 --workload ci
serve:
	cargo run --locked -- serve
bench: build
	python3 scripts/bench.py
screenshots:
	python3 scripts/screenshots.py
