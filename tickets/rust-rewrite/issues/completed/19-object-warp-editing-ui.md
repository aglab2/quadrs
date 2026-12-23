# 19: Object + warp editing UI

**What to build:** With a level/area loaded, the user sees lists of all objects (regular, macro, special) and warps (normal, painting, instant), can select any item, edit its fields in a property panel, and see the change reflected immediately. Edits are held in memory until saved.

**Blocked by:** 18 — ROM open + level/area selection UI

**Status:** completed

- [x] Tabbed or split view separating objects and warps
- [x] All three object types and all three warp types listed and editable
- [x] Property panel fields match those in the current C# property grid for each type
- [x] In-memory dirty state tracked; unsaved indicator shown
- [x] Add and delete operations for objects and warps where current Quad64 supports them

Note: the original Quad64 has no add or delete operation for objects or warps, so none is offered. Its F1-F8 object clipboard slots are not ported.
