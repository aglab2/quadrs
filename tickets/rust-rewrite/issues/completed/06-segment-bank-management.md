# 06: Segment bank management

**What to build:** A `SegmentBanks` type tracks which ROM ranges are loaded into which segment slots. Callers can resolve a segmented address to a ROM offset. Segment 0x02 and 0x15 initialization follows the same rules as the current Quad64 C# code, including the quirks tested by the spec's edge-case list.

**Blocked by:** 05 — LevelScript parsing

**Status:** completed

- [x] `SegmentBanks` type with load, unload, and resolve operations
- [x] Segment 0x02 and 0x15 initialization behavior matches current Quad64
- [x] Resolving an unmapped segment returns a typed `Error` rather than panicking
- [x] Tests covering normal load/resolve flow and the 0x02/0x15 edge cases
- [x] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
