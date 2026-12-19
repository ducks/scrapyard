SHELL := /bin/bash
.DEFAULT_GOAL := help
.PHONY: help setup format lint test check build clean release-check release serve
help:
	@echo 'Scrapyard: setup format lint test check build clean release-check release serve'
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
	cargo build --locked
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
serve:
	cargo run --locked -- serve
