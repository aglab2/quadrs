# 54: Filtered textures are half a texel further

**What to build:** Whole texture coordinates are the centers of filtered texels, as on the console, so skies made of tiles have no seams, such as the one of the first course of EFTJDE.

**Blocked by:** 52 — Masks decide how textures repeat

**Status:** completed

- [x] The viewer moves filtered textures by half a texel, also the second ones. The GPU has the centers of texels at halves, so before, the edges of tiles blended with the opposite edge
- [x] Lists that turn the filter off (`G_TF_POINT`) are drawn with point sampling and are not moved, as in GLideN64. Without a setting, textures are filtered, as the game does
- [x] The comparison with the original viewer takes the half texel back, because the original does not have it
- [x] Real-ROM verification: `cargo test --test viewer` checks the 16 sky tiles of level `09` of `EFTJDE.z64`, and `cargo test --test forks` that `mm.z64` has textures of both kinds. In `us.json` every row of `meshes` gains `filter`, always `Linear`, and nothing else changes
