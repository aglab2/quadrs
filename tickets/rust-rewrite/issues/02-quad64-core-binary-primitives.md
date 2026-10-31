# 02: quad64-core binary I/O primitives

**What to build:** Any crate in the workspace can depend on `quad64-core` and use its helpers to read a file into a byte buffer, convert between big- and little-endian integer values, apply a write-mask patch to a buffer, and propagate typed errors. A developer calling these helpers in a unit test gets deterministic, correct results.

**Blocked by:** 01 — Rust workspace scaffold + CI

**Status:** ready-for-agent

- [ ] `FileBuffer` type wraps a `Vec<u8>` loaded from disk; supports cursor-based reads and writes
- [ ] Endian conversion helpers for u8/u16/u32/u64 in both directions
- [ ] Write-mask/patch primitive: apply a `(offset, mask, value)` triple to a buffer
- [ ] Shared `Error` and `Result` types covering I/O, invalid data, and unsupported format variants
- [ ] Serialization helpers for JSON round-trips (serde integration)
- [ ] Unit tests for each primitive with edge-case coverage
