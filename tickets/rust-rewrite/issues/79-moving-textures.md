# 79: Lava, quicksand and waterfalls

**What to build:** Surfaces with moving textures are drawn, standing still. Today there are holes where the game has the lava of Lethal Lava Land and the quicksand of Shifting Sand Land.

**Blocked by:** None

**Status:** open

The game builds these surfaces in native code, called by the geo layout with a number (`geo_movtex_draw_nocolor`, `geo_movtex_draw_colored`, `geo_movtex_draw_colored_no_update`, `geo_movtex_draw_colored_2_no_update`). The number selects an entry of a table in the engine, with the vertices, texture, color, display lists and layer. We parse the call but draw nothing.

- [ ] The tables and the texture list are read from the ROM, not copied into our data
- [ ] The surfaces are drawn with the texture, color, opacity and layer of their entry, at the texture offset stored in the ROM
- [ ] Areas have them: lava in Lethal Lava Land and Bowser in the Fire Sea, sand in and around the pyramid, and the waterfalls of the castle grounds, Tall, Tall Mountain and the Cavern of the Metal Cap
- [ ] Object models have them too: the quicksand pits of Shifting Sand Land, the pit in the pyramid and the treadmills of Tick Tock Clock
- [ ] They are always drawn, without a setting, as they are part of the level
- [ ] Decomp ROMs work when the functions and tables can be identified. In other ROMs, unknown functions draw nothing, as today
- [ ] Real-ROM verification: `us.json` has every surface with its area or model, texture, layer and triangle count, compared with the tables in the decomp. Rendered views of Shifting Sand Land and Lethal Lava Land are reviewed

Not part of this: animation, and surfaces placed by the water boxes of the collision (ticket 80).
