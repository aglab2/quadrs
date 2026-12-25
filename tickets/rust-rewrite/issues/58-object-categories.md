# 58: Object categories

**What to build:** "Group by" also offers categories, which say what an object is to the player. See ADR 0002.

**Blocked by:** 56 — Search, group and sort the object list

**Status:** open

- [ ] The categories are Coins, Stars, Containers, Enemies, 1-Ups & Caps, Signs & NPCs, Warps & Doors, Platforms & Scenery, and Other
- [ ] A bundled table in `quad64-sm64/data` gives each behavior its category; model and parameters are not looked at
- [ ] Behaviors are found by address in retail-based ROMs and by name in decomp builds, through one lookup that ticket 61 uses too. Guessed names count, descriptions such as `calls bhv_warp_loop` do not
- [ ] Behaviors missing from the table are "Other"
- [ ] `0x13002A48`, which many static objects share, is scenery
- [ ] All 287 behaviors placed in retail are in the table. Those deliberately in "Other" are listed in this ticket
- [ ] Real-ROM verification: `us.json` has the category of every placed behavior, and the `forks` test counts how many objects of each decomp ROM are "Other"

Proposed for the doubtful ones, to be reviewed:

| Behavior | Category |
|---|---|
| Breakable boxes, `!` boxes, jumping box | Containers |
| Coin formation, blue coin switch | Coins |
| Hidden star and red coin star spawners, star secrets, treasure chests | Stars |
| Hidden 1-up and its triggers, recovery heart, cap switch, Koopa shell | 1-Ups & Caps |
| Toad, pink Bob-omb, penguins, Ukiki, MIPS, Hoot, Dorrie, Yoshi | Signs & NPCs |
| Bosses, Amp, Tox Box, Thwomp, Grindel, Heave-Ho | Enemies |
| Fire spewer, flame thrower, metal balls | Platforms & Scenery |
| Mario start points, cannons | Warps & Doors |
| Fish, birds, butterflies, trees, poles, water mist | Platforms & Scenery |
| Ambient sounds, water level controls, unidentified checks | Other |
