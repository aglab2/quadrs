# Quad64 Rust Rewrite

This repository contains the Rust rewrite of Quad64.

## Workspace

The workspace includes the following crates:

- `quad64-core`
- `quad64-sm64`
- `quad64-app`
- `quad64-cli`

## Build and test

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

## Run the CLI

```bash
cargo run -p quad64-cli
```
