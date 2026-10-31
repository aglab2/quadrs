# 22: 3D level geometry display

**What to build:** When a level/area is loaded, the 3D viewport renders the level's geometry by walking the GeoLayout tree and executing the Fast3D display-list commands. The visual result matches what the current Quad64 viewer shows for the same level/area.

**Blocked by:** 21 — 3D renderer foundation; 18 — ROM open + level/area selection UI; 10 — Fast3D parsing

**Status:** ready-for-agent

- [ ] GeoLayout tree walked and display-list pointers collected on level load
- [ ] Fast3D commands translated to draw calls (triangles, textures)
- [ ] Textures decoded and uploaded to GPU using the texture encode/decode layer
- [ ] Visual output matches current Quad64 viewer for at least three test levels
