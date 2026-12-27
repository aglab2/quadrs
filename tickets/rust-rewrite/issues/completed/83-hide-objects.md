# 83: Hide objects that never appear

**What to build:** A checkbox that hides objects which are turned off in every act. Hacks leave many of them in their levels, where they clutter the 3D view.

**Blocked by:** None

**Status:** completed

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

- [x] "Hide objects that never appear" hides regular objects with an empty act mask, with any selected act. Macro and special objects have no mask and are never hidden
- [x] It is in Settings below "Draw Object Models", off by default and saved
- [x] Hidden objects have no model and no box in the 3D view and cannot be clicked there
- [x] They are hidden in the object list too, also when searching. To turn one on again, switch the setting off: "Group by acts" has them under "Never appears"
- [x] Selected objects are always shown
- [x] Changing the acts of an object shows or hides it at once
- [x] Objects outside the selected act are still grayed out, not hidden. ADR 0002 gets a note on the difference
- [x] Real-ROM verification: a test finds none to hide in retail and the numbers above in the hacks, skipping missing ROMs. An edited retail object with no acts is hidden

Decided with the user: "empty" means turned off in all acts. Objects without a model are not hidden.

## Result

- Nothing is added to `us.json`, as retail has no such objects. The counts of the hacks are in the `forks` test, and the `viewer` test turns off all acts of a retail object.
