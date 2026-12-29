.PHONY: build clean

build:
	cargo fmt
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked
	cargo install --locked --path .
	cargo clean -p cimate
	cargo clean --release -p cimate

clean:
	cargo clean
