# 79: Lava, quicksand and waterfalls

**What to build:** Surfaces with moving textures are drawn, standing still. Today there are holes where the game has the lava of Lethal Lava Land and the quicksand of Shifting Sand Land.

**Blocked by:** None

**Status:** completed

The game builds these surfaces in native code, called by the geo layout with a number (`geo_movtex_draw_nocolor`, `geo_movtex_draw_colored`, `geo_movtex_draw_colored_no_update`, `geo_movtex_draw_colored_2_no_update`). The number selects an entry of a table in the engine, with the vertices, texture, color, display lists and layer. We parse the call but draw nothing.

- [x] The tables and the texture list are read from the ROM, not copied into our data
- [x] The surfaces are drawn with the texture, color, opacity and layer of their entry, at the texture offset stored in the ROM
- [x] Areas have them: lava in Lethal Lava Land and Bowser in the Fire Sea, sand in and around the pyramid, and the waterfalls of the castle grounds, Tall, Tall Mountain and the Cavern of the Metal Cap
- [x] Object models have them too: the quicksand pits of Shifting Sand Land, the pit in the pyramid and the treadmills of Tick Tock Clock
- [x] They are always drawn, without a setting, as they are part of the level
- [x] Decomp ROMs work when the functions and tables can be identified. In other ROMs, unknown functions draw nothing, as today
- [x] Real-ROM verification: `us.json` has every surface with its area or model, texture, layer and triangle count, compared with the tables in the decomp. Rendered views of Shifting Sand Land and Lethal Lava Land are reviewed

Not part of this: animation, and surfaces placed by the water boxes of the collision (ticket 80).

## Result

- `moving_texture.rs` finds the tables of the engine and the list of textures by their shape. The code of the called function shows which table it uses. A surface then goes through the same display list code as everything else, for areas and objects.
- The surfaces of retail are 22, in 7 levels. `moving_surfaces` in `us.json` has them all.
- The oracle in `tools/oracle/decomp` reads the same tables from `moving_texture.c`. `rom_verify` compares all 22 surfaces and their 32 display lists with it, and the vertices of the areas with retail.
- Also found in the builds of PJ74 and Golf Course, in mgs, EFTJDE and in the hacks made with retail tools.
- The vertices of a table have no mark for their format. Tables without colors in the vertices are those with a translucent entry.
- The comparison with the pictures of the original viewer leaves these surfaces out, because it did not draw them.
- Changes in other golden sections are only in these 7 levels: more meshes, textures, fog colors and dumped display lists.
