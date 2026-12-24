# 46: Invisible walls

**What to build:** The 3D view shows the invisible walls of the level, found with the same logic as Hack64-CV.

**Blocked by:** 45 — Course names from the ROM

**Status:** completed

- [x] Exposed ceilings, places without a floor and leaky wall edges are found by the movement and collision code of the game
- [x] The wall fix of Frame, the highest floor rule, extended boundaries and the level size are read from the code in the ROM
- [x] Solid objects are included where the level places them, for the chosen act
- [x] The 3D view draws them, in the background and again after edits, with a choice of kinds
- [x] Real-ROM verification: every wall equals the output of Hack64-CV, `us.json` has them for all areas of retail

Note: the original Quad64 has no such feature, the reference is `src/probe` and `src/collision` of Hack64-CV (GPLv3). ROMs whose collision code is not recognized, such as decomp builds, are searched with the rules of retail and the view says so.
