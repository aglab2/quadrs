# 80: Water and mist

**What to build:** Water and mist are drawn in the 3D view, and can be turned off in Settings.

**Blocked by:** 79 — Lava, quicksand and waterfalls (textures and native calls)

**Status:** completed

`geo_movtex_draw_water_regions` combines two sources: the water boxes at the end of the collision data give the height, and a list of quads with the same number gives the outline, texture and opacity. We do not keep the water boxes.

- [x] `Area` keeps the water boxes: number, corners and height
- [x] The quads are drawn at the height of their box, with their texture, opacity and rotation
- [x] Mist is drawn with its color: yellow in Hazy Maze Cave, red around the Tox Boxes of Shifting Sand Land, white in Jolly Roger Bay
- [x] The mist of Jolly Roger Bay appears only in act 1 and follows the selected act. With "Any act" it is drawn
- [x] Mist is a kind of water box, not a separate mechanism
- [x] Settings has "Draw Water" and "Draw Mist" below "Draw Object Models". Both are on by default and saved
- [x] The lava floor of the volcano uses the same mechanism, but is always drawn
- [x] Wet-Dry World uses the height stored in the ROM, since the game picks the level when Mario enters
- [x] Water does not get in the way of clicking objects
- [x] The Collision Map is unchanged
- [x] Decomp ROMs follow the rule of ticket 79
- [x] Real-ROM verification: `us.json` has every water box and quad per area, with a few checked against the decomp, and rendered views of Jolly Roger Bay and Hazy Maze Cave are reviewed

Decided with the user: "fog" means these mist surfaces. Distance fog of display lists is not part of this, as it would hide far geometry in an editor.

## Result

- `Area.water_boxes` has the boxes. `water.rs` combines them with the quads into `WaterSurface`s: 30 of water, 5 of mist and the volcano floor in retail.
- The list of quads, the texture format, the tint and the layer come from the code of the ROM: it is followed with the number that the geo layout gives. This also finds the numbers that SM64 Editor adds (`0x5000` and up), whose code is copied to RAM, so hacks made with it show their water.
- The kind of a surface comes from its texture format and texture. Everything that is neither water nor mist is always drawn.
- The mist of Jolly Roger Bay is drawn in act 1. In retail it really depends on the first star: it is gone once that is collected. HackerSM64 checks the act.
- `us.json` has `water_boxes` and `water_surfaces`. `rom_verify` compares all 36 surfaces of the decomp ROM with its C sources.
- Boxes without quads draw nothing, as in the game: they are gas, or water that the level draws itself.
