# 74: Size and facing of objects from their behavior

**What to build:** Objects are drawn at the size their behavior gives them, and billboards face the camera. Today the 3D view uses the model as it is stored.

**Blocked by:** 73

**Status:** open

- [ ] The scale set by the start of a behavior script (command `32`) applies to the model, its box and clicking. In retail this includes flames (7x), Penguin Crossing Bridge (6x), Racing Penguin and Wiggler (4x), Unagi (3x), Chain Chomp (2x), and Koopa, Fly Guy and Monty Mole (1.5x)
- [ ] A scale of 0, as in Swoop, is ignored, since the object only grows when it wakes up
- [ ] Scales set by native code are looked up in the decomp and kept in a bundled table by behavior, for retail only. Small breakable boxes and Goombas are the first to check
- [ ] Objects with a billboard flag in their behavior or a billboard node in their geo layout, such as trees and coins, turn to the camera. Their boxes and clicking follow. In the customer's picture of the castle grounds, one tree is seen from its edge and is only a thin line
- [ ] The dump prints a scale of 700 as 7%, but it is 700%. It is fixed, unless the recorded output of the original has the same text
- [ ] Coordinates, exports and everything written to the ROM do not change
- [ ] Real-ROM verification: `us.json` has scale and billboard flag per object, and a rendered view of retail trees and enemies is reviewed
