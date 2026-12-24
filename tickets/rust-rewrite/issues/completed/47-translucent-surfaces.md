# 47: Translucent surfaces in the 3D viewer

**What to build:** Surfaces that the game blends with what is behind them are see-through in the viewer.

**Blocked by:** 46 — Color combiners in the 3D viewer

**Status:** completed

- [x] A surface is translucent when its render mode blends with the frame. `FORCE_BL` alone is not enough, `G_RM_OPA_SURF` has it too
- [x] Display lists that set no render mode use the one of their layer, from the table in the ROM. Forks have 8 to 17 layers in different orders
- [x] Models loaded from display lists use the layer of their level command
- [x] Translucent surfaces are drawn after all others, by layer, and write depth only if their mode does. Decals are moved towards the camera
- [x] The geometry mode decides which faces of translucent surfaces are culled. Its bits differ between Fast3D and F3DEX2
- [x] Every model starts with a fresh combiner state, so the environment alpha of one model does not make the next one invisible
- [x] Real-ROM verification: `translucency` of `combined_meshes` in `us.json`, `cargo test --test forks` compares the layers with the sources of every fork

Note: the original draws translucent surfaces as opaque ones, such as the light shaft in the castle. `viewer` therefore removes materials before it compares pictures with the original, with the same limits as before; blending has its own test. In `us.json` more meshes are combined ones: translucent surfaces now have the alpha of their vertices and are separate from opaque ones with the same texture. The number of indices of every model is the same.

Not emulated: opacity that the game changes at run time, such as that of Boos, and the order of overlapping translucent surfaces in one layer, which the game does not sort either.
