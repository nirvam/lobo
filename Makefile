.PHONY: all check check-web test lint lint-web fmt fmt-check build build-tui build-gui build-web run-tui run-gui serve-web licenses clean

all: fmt-check lint test

check:
	cargo check --workspace --all-targets

check-web:
	cargo check -p lobo-gui --target wasm32-unknown-unknown

test:
	cargo test --workspace

lint:
	cargo clippy --workspace --all-targets -- -D warnings

lint-web:
	cargo clippy -p lobo-gui --target wasm32-unknown-unknown -- -D warnings

fmt:
	cargo fmt --all

fmt-check:
	cargo fmt --all -- --check

build:
	cargo build --workspace --release

build-tui:
	cargo build -p lobo-tui --release

build-gui:
	cargo build -p lobo-gui --release

build-web:
	cd crates/lobo-gui && trunk build --release

run-tui:
	cargo run -p lobo-tui

run-gui:
	cargo run -p lobo-gui

serve-web:
	cd crates/lobo-gui && trunk serve

licenses:
	cargo about generate --workspace --offline about.hbs -o THIRD_PARTY_LICENSES.html

clean:
	cargo clean
	rm -rf crates/lobo-gui/dist
