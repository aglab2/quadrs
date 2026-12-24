# 46: Color combiners in the 3D viewer

**What to build:** Surfaces are drawn with the color combiner of their display list, 2-cycle mode included.

**Blocked by:** 22 — 3D level geometry display

**Status:** completed

- [x] Combiner, cycle type, render mode, environment and primitive colors are read from display lists
- [x] In 2-cycle mode both cycles run in the fragment shader, with the texels swapped in the second one
- [x] The texture of tile 1 is found through the TMEM address it was loaded to, and is listed in the texture editor
- [x] In 1-cycle mode the combiner is used when its color needs more than texture and shade; all other surfaces are drawn as before
- [x] Translucent combined surfaces are drawn after all others
- [x] Real-ROM verification: `combined_meshes` in `us.json`, `cargo test --test forks` checks Goomba Valley of `EFTJDE.z64`, retail still matches the pictures of the original viewer

Note: the original Quad64 ignores combiners except for one that means "no texture", so this goes beyond it on purpose. In `us.json` the meshes of models with combined surfaces changed: their colors have the alpha of the vertices, and surfaces that share a texture but not a material are separate meshes. The number of indices of every model is the same. The four surfaces of the castle (level 06) that blend two textures now start with the texture of tile 0 instead of the last one loaded, which changes the order in `texture_lists`.

Not emulated: fog, noise, level of detail (always the nearest) and the alpha of 1-cycle surfaces whose color is only texture and shade.
