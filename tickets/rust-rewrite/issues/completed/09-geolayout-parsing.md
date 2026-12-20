# 09: GeoLayout parsing

**What to build:** Given a segment-resolved GeoLayout entry point, the parser returns a typed command tree. Unknown commands are preserved as opaque nodes. The tree can be walked to enumerate all referenced display-list pointers.

**Blocked by:** 06 — Segment bank management

**Status:** ready-for-agent

- [ ] All GeoLayout commands handled by the current C# `GeoScripts.cs` are parsed into typed variants
- [ ] Unknown commands preserved as opaque nodes
- [ ] Display-list pointer enumeration used by the Fast3D parser
- [ ] Tests against fixture ROM GeoLayout data
- [ ] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
