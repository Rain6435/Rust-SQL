.PHONY: all build release test fmt fmt-check clippy doc docs-dev docs-build install-hooks run-gui run-tui run-web web-smoke clean

all: fmt-check clippy test build

build:
	cargo build

release:
	cargo build --release

test:
	cargo test

fmt:
	cargo fmt --all

fmt-check:
	cargo fmt --all -- --check

clippy:
	cargo clippy --all-targets -- -D warnings

doc:
	cargo doc --no-deps --open

docs-dev:
	cd docs && npm run dev

docs-build:
	cd docs && npm run build

install-hooks:
	git config core.hooksPath .githooks
	chmod +x .githooks/pre-commit .githooks/commit-msg .githooks/pre-push

run-gui:
	cargo run -- --gui

run-tui:
	cargo run -- --tui

run-web:
	cargo run -- --web --port 8080

clean:
	cargo clean

# Browser smoke test for the web UI (needs a running --web server and Playwright; see web/tests/smoke.mjs)
web-smoke:
	node web/tests/smoke.mjs
