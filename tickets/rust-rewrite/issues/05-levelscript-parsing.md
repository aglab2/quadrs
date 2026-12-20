# 05: LevelScript parsing

**What to build:** Given a normalized ROM and a level entry point, the parser walks the level script and returns a typed command tree representing every command in the script, including unrecognized commands stored as opaque byte sequences so they are not silently dropped.

**Blocked by:** 03 — ROM format detection + region identification; 04 — MIO0 decode/encode

**Status:** ready-for-agent

- [ ] All level script commands currently handled by Quad64 are parsed into typed variants
- [ ] Unrecognized commands are preserved as `Unknown { opcode, data }` variants
- [ ] Command tree can be serialized back to bytes (identity round-trip for unmodified trees)
- [ ] Parser tested against fixture ROMs for NA and at least one other region
- [ ] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
