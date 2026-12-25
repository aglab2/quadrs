# 57: Selected act

**What to build:** The user picks an act beside the search controls, and objects that do not appear in it are grayed out in the list and the 3D view. See ADR 0002.

**Blocked by:** 56 — Search, group and sort the object list

**Status:** open

- [ ] The choices are "Any" and acts 1 to 6. "Any" is the default and grays out nothing
- [ ] Objects outside the act are grayed out, not hidden, and can still be selected and edited
- [ ] Closing the search controls keeps the act; the magnifying glass button is then highlighted and names it, such as "Act 3"
- [ ] The 3D view grays out both boxes and models; `Draw` and the shader need a new field for models
- [ ] The invisible wall search uses the same act and loses its own control. With "Any" it searches act 1, its default today
- [ ] Levels outside the main courses keep the rule of `game_act`: act 1 for other courses, 0 without a course. The control is disabled there
- [ ] `is_in_act` is the one test for the list, the 3D view and the wall search
- [ ] Changing the mask of an object updates its color at once
- [ ] Real-ROM verification: `us.json` has the number of objects per area and act for retail, and existing `invisible_walls` records do not change

Decide in review: `is_in_act` lets only `0x1F` through when there is no act, so an object with `0x3F` in the castle counts as absent. Retail has none (all 64 are in main courses), hacks may. In `level_cmd_place_object` of HackerSM64, `0x1F` has no special meaning, so there it leaves out act 6. The glossary says the game treats both masks as every act. Proposed: check the code in the retail ROM, follow each engine in `is_in_act`, keep one "All acts" group in the list, and correct the glossary.
