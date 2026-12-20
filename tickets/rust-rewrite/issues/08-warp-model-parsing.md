# 08: Warp model parsing

**What to build:** Given a loaded area, the library parses all three warp types (normal, painting, instant) into typed structs that a caller can read and modify. The parsed structs round-trip back to their original bytes when unmodified.

**Blocked by:** 06 — Segment bank management

**Status:** ready-for-agent

- [ ] `Warp`, `PaintingWarp`, `InstantWarp` structs matching fields in current C# `Warp`/`WarpInstant`
- [ ] All three types parsed from segment data
- [ ] Identity round-trip test for each warp type against fixture ROM
- [ ] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
