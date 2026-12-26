# 74: Size and facing of objects from their behavior

**What to build:** Objects are drawn at the size their behavior gives them, and billboards face the camera. Today the 3D view uses the model as it is stored.

**Blocked by:** 73

**Status:** completed

- [x] The scale set by the start of a behavior script (command `32`) applies to the model, its box and clicking. In retail this includes flames (7x), Penguin Crossing Bridge (6x), Racing Penguin and Wiggler (4x), Unagi (3x), Chain Chomp (2x), and Koopa, Fly Guy and Monty Mole (1.5x)
- [x] A scale of 0, as in Swoop, is ignored, since the object only grows when it wakes up
- [x] Scales set by native code are looked up in the decomp and kept in a bundled table by behavior, for retail only. Small breakable boxes and Goombas are the first to check
- [x] Objects with a billboard flag in their behavior or a billboard node in their geo layout, such as trees and coins, turn to the camera. Their boxes and clicking follow. In the customer's picture of the castle grounds, one tree is seen from its edge and is only a thin line
- [x] The dump prints a scale of 700 as 7%, but it is 700%. It is fixed, unless the recorded output of the original has the same text
- [x] Coordinates, exports and everything written to the ROM do not change
- [x] Real-ROM verification: `us.json` has scale and billboard flag per object, and a rendered view of retail trees and enemies is reviewed

## Result

- Scales from native code, and the case of the switch for boxes with colors, are in `ObjectLooks.json`. Each one was compared with the constants in the machine code of the retail ROM. Scales that change while playing are left out, such as those of Swoop, of hidden Mr. Blizzards and of a shrinking Wiggler.
- Water Mist keeps its stored size. The game draws it 21 times larger, but nearly transparent, and the opacity is only set at run time. It would be a white wall.
- The place of a billboard depends on the nodes above it, so geo layouts are now followed as the game does it: node transforms apply to their children only, a switch shows one case, and the far version of a model with two levels of detail is hidden. This was planned for ticket 75.
- Objects with parts moved by an animation, such as doors, look odd until ticket 75.
- The text of a scale in the dump stays: it was the same in the output of the original.
- `models` and `visible_bounds` in `us.json` are still of the stored model. What is drawn is in the new sections `object_looks` and `object_models`.
