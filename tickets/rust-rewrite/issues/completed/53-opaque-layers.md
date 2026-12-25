# 53: Opaque layers have no holes

**What to build:** Surfaces with an opaque render mode ignore the alpha of their texture, such as the ground of Ztar Attack in layer 1.

**Blocked by:** 46 — Color combiners

**Status:** completed

- [x] Only cut out surfaces that multiply texture and shade are drawn without a material. Before, opaque ones were too, which lost their render mode, and the viewer cut holes where the alpha of the texture is low
- [x] Lists that set a cutout render mode in layer 1 keep their holes
- [x] Real-ROM verification: `cargo test --test forks` checks level `10` of `za.z64`. In `us.json`, 3169 opaque meshes gain a row in `combined_meshes`. Vertices of opaque meshes keep their alpha, and meshes shared by opaque and cut out triangles are split. The number of triangles per model and texture does not change
