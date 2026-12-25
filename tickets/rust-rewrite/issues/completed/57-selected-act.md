# 57: Selected act

**What to build:** The user picks an act beside the search controls, and objects that do not appear in it are grayed out in the list and the 3D view. See ADR 0002.

**Blocked by:** 56 — Search, group and sort the object list

**Status:** completed

- [x] The choices are "Any" and acts 1 to 6. "Any act" is the default and grays out nothing
- [x] Objects outside the act are grayed out, not hidden, and can still be selected and edited
- [x] Closing the search controls keeps the act; the magnifying glass button is then highlighted and names it, such as "Act 3"
- [x] The 3D view grays out both boxes and models; `Draw` and the shader need a new field for models
- [x] The invisible wall search uses the same act and loses its own control. With "Any act" it searches act 1, its default today
- [x] Levels outside the main courses keep the rule of `game_act`: act 1 for other courses, 0 without a course. The control is disabled there
- [x] `is_in_act` is the one test for the list, the 3D view and the wall search
- [x] Changing the mask of an object updates its color at once
- [x] Real-ROM verification: `us.json` has the number of objects per area and act for retail, and existing `invisible_walls` records do not change

Decided: the code of retail shows an object if its mask has the bit of the act or is `0x1F`. The forks PJ74, SM74, StarRoadN64 and Monstrous Manor keep the second rule, the others dropped it, so there `0x1F` leaves out act 6. The rule is read from the handler of the command and compared with the sources of every fork in the `forks` test. Levels without a course keep the act that was played last, so `0x3F` always appears there, also in the wall search, which left it out before. No record of `us.json` changed.
