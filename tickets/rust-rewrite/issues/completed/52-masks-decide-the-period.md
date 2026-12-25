# 52: Masks decide how textures repeat

**What to build:** A texture repeats after as many texels as its mask says, and texels that were not loaded show what earlier loads left in TMEM, as on the console.

**Blocked by:** 48 — TMEM emulation

**Status:** completed

- [x] The period of an axis that is not clamped comes from its mask alone. Before, it was the size of the tile when TMEM did not hold one image of the size of the mask, which no hardware does
- [x] Only with the Fast3D microcode, `SetTileSize` of 16x2 shrinks larger masks to 16x2, as in GLideN64. Old level importers write solid colors this way
- [x] The texture editor still lists the part of a texture that is one image in the ROM (`ModelTexture::stored`)
- [x] Real-ROM verification: `cargo test --test forks` checks the 25 solid colors of `ma-opt.z64`, and the water of `EFTJDE.z64`, whose tiles are smaller than the texture. `us.json` does not change

Visible changes: the second textures of water in EFTJDE (levels `05` and `18`) are whole. In `ma-opt.z64` 12 textures of 8x8 with masks of 8x128 show leftovers of other textures on 1591 triangles. A few surfaces of `mm`, `PJ74` and `mgs` change too. The other ROMs look the same.

Not emulated: TMEM is cleared for every model, so leftovers of other models are missing.
