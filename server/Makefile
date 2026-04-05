.PHONY: build release clean test check fix run run-release bench dump

build:
	cargo build

release:
	cargo build --release

clean:
	cargo clean

test:
	cargo test -- --quiet

check:
	cargo fmt --check
	cargo clippy --all-features -- -D warnings
	cargo test -- --quiet
	cargo build

fix:
	cargo fmt
	cargo clippy --fix --allow-dirty --allow-staged

run:
	cargo run

run-release:
	cargo run --release

bench:
	cargo bench

dump:
	@echo "Usage: curl -s -X POST http://localhost:3000/diff -H 'Content-Type: application/json' -d '{...}' | cargo run -- --dump"
