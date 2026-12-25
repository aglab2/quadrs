# 58: Object categories

**What to build:** "Group by" also offers categories, which say what an object is to the player. See ADR 0002.

**Blocked by:** 56 — Search, group and sort the object list

**Status:** completed

- [x] The categories are Coins, Stars, Containers, Enemies, 1-Ups & Caps, Signs & NPCs, Warps & Doors, Platforms & Scenery, and Other
- [x] A bundled table in `quad64-sm64/data` gives each behavior its category; model and parameters are not looked at
- [x] Behaviors are found by address in retail-based ROMs and by name in decomp builds, through one lookup that ticket 61 uses too. Guessed names count, descriptions such as `calls bhv_warp_loop` do not
- [x] Behaviors missing from the table are "Other"
- [x] `0x13002A48`, which many static objects share, is scenery
- [x] All 287 behaviors placed in retail are in the table. Those deliberately in "Other" are listed in this ticket
- [x] Real-ROM verification: `us.json` has the category of every placed behavior, and the `forks` test counts how many objects of each decomp ROM are "Other"

The doubtful ones:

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

Deliberately "Other" in retail: `13001298`, `13001BF4`, `13002620`, `13002998`, `13002E3C`, `13003C30`, `13003C44`, `13003C7C`, `13003C90`, `13003CA4`, `130053C4` and `130053DC`. They are sounds, checks and helpers without a use for the player.

Addresses and names were matched with the vanilla build of HackerSM64, which places the same objects at the same positions: 286 of the 287 behaviors have one name each. The behaviors between them were matched by the order of the scripts, where both sides have the same number.
