# 07: Level/Area/Object model parsing

**What to build:** Given a loaded segment bank, the library parses all levels, their areas, and the three object types (regular, macro, special) into typed Rust structs. A developer can iterate over every object in an area and read its position, behavior pointer, and parameters.

**Blocked by:** 06 — Segment bank management

**Status:** ready-for-agent

- [ ] `Level`, `Area`, `Object3D` (regular), `MacroObject`, `SpecialObject` structs with all fields present in the current C# `Object3D` and related classes
- [ ] Parser populates structs from segment-resolved byte ranges
- [ ] Tests verify field values against known fixture ROMs
- [ ] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
