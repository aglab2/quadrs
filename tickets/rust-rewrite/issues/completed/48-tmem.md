# 48: TMEM emulation

**What to build:** Textures are decoded from an emulated 4 KB texture memory, as on the console, instead of from the last image a display list named.

**Blocked by:** 46 — Color combiners in the 3D viewer

**Status:** completed

- [x] `LoadBlock`, `LoadTile` and `LoadTLUT` write to TMEM, with swapped odd lines and RGBA32 split between the halves (`tmem.rs`)
- [x] Tiles are decoded from TMEM with their own format, line, palette, masks, mirroring and clamping. A tile without a mask clamps
- [x] First and second textures use the same code, start at the tile that `gSPTexture` names, and respect tile offsets and shifts
- [x] CI textures use the palette of their tile, RGBA16 or IA16
- [x] Every word remembers where it came from, so the texture editor still finds textures in the ROM. Textures that are not stored in one piece cannot be replaced
- [x] Surfaces whose combiner reads no texture are not textured, and constant colors are drawn as such
- [x] Real-ROM verification: `us.json`, `cargo test --test forks` compares slices of a large texture in PJ74 with the image

Changes in `us.json`, all in `meshes` and what is derived from them. The number of indices of every model is the same.

- Triangles drawn with a shade-only combiner no longer keep the last texture, such as most of Mario. This also adds and removes meshes, which shifts the ids of others
- Untextured meshes are white. Their texture had the light color, which the vertices already have
- `wrap` of tiles without a mask is clamp. Mirrored tiles are mirrored
- The star texture `0302A6F0` is 32x64, as its display list loads it

Not emulated: textures that the game scrolls or replaces at run time, and level of detail.
