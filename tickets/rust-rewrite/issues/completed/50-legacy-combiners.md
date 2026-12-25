# 50: Combiners of hacks made for inaccurate plugins

**What to build:** Levels of hacks such as Last Impact look as their author saw them, although their display lists are wrong for the console.

**Blocked by:** 46 — Color combiners in the 3D viewer

**Status:** completed

- [x] In 1-cycle mode the first half of the combiner is used, not the second one that the console reads. Last Impact has 190131 triangles that set a 2-cycle combiner without turning on 2-cycle mode
- [x] Turning the texture off selects the shade-only combiner until another one is set
- [x] Both apply only to ROMs with the Fast3D microcode of the retail game, as `LegacySm64ToolsHacks` in GLideN64. F3DEX2 and F3DEX3 follow the console
- [x] Real-ROM verification: `cargo test --test forks` counts textured triangles in two models of `li.z64`. `us.json` does not change, and neither do the triangles of the other ROMs in `_testing`

Not ported from GLideN64: 2-cycle combiners with two equal halves and the fog render mode `C8113078` in 1-cycle mode, which no display list in the ROMs we have needs, and masks of 16x2 tiles, which already work (ticket 51).
