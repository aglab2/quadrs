# 13: ROM mutation rules (objects + warps)

**What to build:** A developer can modify an `Object3D`, `MacroObject`, `SpecialObject`, or any warp type and write the change back into the ROM buffer using the correct byte-patch logic. The resulting bytes match what the current C# Quad64 would produce for the same edit.

**Blocked by:** 07 — Level/Area/Object model parsing; 08 — Warp model parsing

**Status:** ready-for-agent

- [ ] Write-back for all three object types and all three warp types
- [ ] Byte-diff tests: make a known edit, assert the patched buffer matches a golden fixture
- [ ] No silent data loss for fields not explicitly modified
- [ ] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
