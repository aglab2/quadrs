# 10: Fast3D parsing

**What to build:** Given a display-list pointer from the GeoLayout tree, the parser returns a typed Fast3D command sequence. Unknown commands are preserved. The command sequence can be walked to enumerate all texture image references.

**Blocked by:** 09 — GeoLayout parsing

**Status:** ready-for-agent

- [ ] All Fast3D commands handled by the current C# `Fast3DScripts.cs` are parsed into typed variants
- [ ] Unknown commands preserved as opaque nodes
- [ ] Texture image reference enumeration exposed for the texture editor
- [ ] Tests against fixture ROM display-list data
