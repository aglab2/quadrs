# 10: Fast3D parsing

**What to build:** Given a display-list pointer from the GeoLayout tree, the parser returns a typed Fast3D command sequence. Unknown commands are preserved. The command sequence can be walked to enumerate all texture image references.

**Blocked by:** 09 — GeoLayout parsing

**Status:** completed

- [x] All Fast3D commands handled by the current C# `Fast3DScripts.cs` are parsed into typed variants
- [x] Unknown commands preserved as opaque nodes
- [x] Texture image reference enumeration exposed for the texture editor
- [x] Tests against fixture ROM display-list data
- [x] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
