# 49: Display lists run in the order of their layers

**What to build:** A display list that relies on the texture or combiner of an earlier one gets those of the list that the game draws before it.

**Blocked by:** 48 — TMEM emulation

**Status:** completed

- [x] The display lists of a geo layout are run layer by layer, and in the order of the layout within a layer, as `geo_process_master_list_sub` does
- [x] `display_lists` of a model and script dumps keep the order of the layout
- [x] Every model starts with a fresh material. Geometry mode, texture scale and light color no longer leak from the model before, which would have doubled the texture coordinates of coins after metal Mario
- [x] Real-ROM verification: `us.json`, `cargo test --test forks` checks that a decal in MA2 no longer replaces the texture of the planks around it, `cargo test --test service` checks the texture coordinates of coins and of the winged metal cap

Changes in `us.json`. The triangles of every model are the same.

- `meshes`: 228 triangles of metal Mario (`01`) have the metal texture instead of none. The winged metal cap (`85`) has usable texture coordinates, they were almost 0. `66` and `67` are white where they had the light color of another model. The particle `8A` shows the color of another animation frame, all of its frames are drawn at once
- `combined_meshes`, `textures`, `texture_lists`, `fog_rom` of `models` and `skies`: only the order
- `texture_edits`: the import test takes the first texture of each kind, which is another one in level `0C`

Not emulated: a render mode still does not carry over to the next list of its layer, because all branches of a switch are run and one would change the next.
