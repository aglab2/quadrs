# 80: Water and mist

**What to build:** Water and mist are drawn in the 3D view, and can be turned off in Settings.

**Blocked by:** 79 — Lava, quicksand and waterfalls (textures and native calls)

**Status:** open

`geo_movtex_draw_water_regions` combines two sources: the water boxes at the end of the collision data give the height, and a list of quads with the same number gives the outline, texture and opacity. We do not keep the water boxes.

- [ ] `Area` keeps the water boxes: number, corners and height
- [ ] The quads are drawn at the height of their box, with their texture, opacity and rotation
- [ ] Mist is drawn with its color: yellow in Hazy Maze Cave, red around the Tox Boxes of Shifting Sand Land, white in Jolly Roger Bay
- [ ] The mist of Jolly Roger Bay appears only in act 1 and follows the selected act. With "Any act" it is drawn
- [ ] Mist is a kind of water box, not a separate mechanism
- [ ] Settings has "Draw Water" and "Draw Mist" below "Draw Object Models". Both are on by default and saved
- [ ] The lava floor of the volcano uses the same mechanism, but is always drawn
- [ ] Wet-Dry World uses the height stored in the ROM, since the game picks the level when Mario enters
- [ ] Water does not get in the way of clicking objects
- [ ] The Collision Map is unchanged
- [ ] Decomp ROMs follow the rule of ticket 79
- [ ] Real-ROM verification: `us.json` has every water box and quad per area, with a few checked against the decomp, and rendered views of Jolly Roger Bay and Hazy Maze Cave are reviewed

Decided with the user: "fog" means these mist surfaces. Distance fog of display lists is not part of this, as it would hide far geometry in an editor.
