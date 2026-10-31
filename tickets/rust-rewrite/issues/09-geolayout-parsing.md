# 09: GeoLayout parsing

**What to build:** Given a segment-resolved GeoLayout entry point, the parser returns a typed command tree. Unknown commands are preserved as opaque nodes. The tree can be walked to enumerate all referenced display-list pointers.

**Blocked by:** 06 — Segment bank management

**Status:** ready-for-agent

- [ ] All GeoLayout commands handled by the current C# `GeoScripts.cs` are parsed into typed variants
- [ ] Unknown commands preserved as opaque nodes
- [ ] Display-list pointer enumeration used by the Fast3D parser
- [ ] Tests against fixture ROM GeoLayout data
