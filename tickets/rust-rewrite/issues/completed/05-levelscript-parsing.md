# 05: LevelScript parsing

**What to build:** Given a normalized ROM and a level entry point, the parser walks the level script and returns a typed command tree representing every command in the script, including unrecognized commands stored as opaque byte sequences so they are not silently dropped.

**Blocked by:** 03 — ROM format detection + region identification; 04 — MIO0 decode/encode

**Status:** completed

- [x] All level script commands currently handled by Quad64 are parsed into typed variants
- [x] Unrecognized commands are preserved as `Unknown { opcode, data }` variants
- [x] Command tree can be serialized back to bytes (identity round-trip for unmodified trees)
- [x] Parser tested against fixture ROMs for NA and at least one other region
- [x] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM

**Notes:**
- Implemented in `quad64-sm64/src/levelscript.rs`; rom_verify area `levelscript` (golden from `tools/oracle/levelscript`, all 31 levels, 6430 commands).
- Only the US ROM is available locally, so the second region (EU) is covered by a synthetic EU fixture ROM in the unit tests; regenerate goldens per region once real EU/JP ROMs are available.
- The walker carries a private minimal segment table mirroring `ROM.cs`; ticket 06 should replace it with `SegmentBanks`. Dump descriptions are not generated yet (script dump tickets).
