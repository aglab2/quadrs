# 01: Rust workspace scaffold + CI

**What to build:** A developer can clone the repo, run `cargo test`, and get a green CI pipeline. The workspace contains four crates (`quad64-core`, `quad64-sm64`, `quad64-app`, `quad64-cli`) with stubbed `lib.rs` / `main.rs` files, a root `Cargo.toml` workspace manifest, and a CI workflow running `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` on every push.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Root `Cargo.toml` defines workspace members `quad64-core`, `quad64-sm64`, `quad64-app`, `quad64-cli`
- [ ] Each crate compiles with `cargo build`
- [ ] CI (GitHub Actions or equivalent) runs fmt, clippy, and test checks and is green
- [ ] `README.md` updated with build instructions
