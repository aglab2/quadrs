# 83: Hide objects that never appear

**What to build:** A checkbox that hides objects which are turned off in every act. Hacks leave many of them in their levels, where they clutter the 3D view.

**Blocked by:** None

**Status:** open

Regular objects with an empty act mask, over all levels:

| ROM | Objects |
|---|---|
| `ma-opt` | 2636 |
| `sr5.5` | 2612 |
| `li` | 1857 |
| `za` | 1382 |
| `EFTJDE` | 3 |
| `StarRoadN64` | 1 |
| Retail US and the other ROMs in `_testing` | 0 |

- [ ] "Hide objects that never appear" hides regular objects with an empty act mask, with any selected act. Macro and special objects have no mask and are never hidden
- [ ] It is in Settings below "Draw Object Models", off by default and saved
- [ ] Hidden objects have no model and no box in the 3D view and cannot be clicked there
- [ ] They stay in the object list, where "Group by acts" already has them under "Never appears", so they can be turned on again
- [ ] Selected objects are always shown
- [ ] Changing the acts of an object shows or hides it at once
- [ ] Objects outside the selected act are still grayed out, not hidden. ADR 0002 gets a note on the difference
- [ ] Real-ROM verification: a test finds none to hide in retail and the numbers above in the hacks, skipping missing ROMs. An edited retail object with no acts is hidden

Decided with the user: "empty" means turned off in all acts. Objects without a model are not hidden.
