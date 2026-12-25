# 73: Tighter boxes around objects

**What to build:** The wireframe box of an object fits what is visible of it.

**Blocked by:** None

**Status:** completed

The customer's example is the row of Bubbly Trees in the castle grounds (level `10`) of the retail US ROM: each tree fills about half the width of its box.

Measured in the retail ROM:

| Cause | Example |
|---|---|
| Transparent borders of textures count | Bubbly Tree: box from a 714x809 quad, visible part 357x587. Flames: 50x50, visible 24x31. Snow, spiky and palm trees: only 13 to 17 units |
| `BOX_MARGIN` adds 25 units on each side of every model | A Goomba of 94x65x70 gets a box of 144x115x120, a Butterfly of 20x0x29 one of 70x50x79 |
| Objects without a model get a 300 unit cube | 614 of 2736 objects |
| `BOX_LOOP` also draws diagonals across the faces | Every box, which makes a row of trees hard to see through |

- [x] The bounds of a model leave out parts of cutout and translucent surfaces that are fully transparent
- [x] The margin is small and fixed, 2 units, enough to keep the lines off the surfaces. No side of a box is shorter than 20 units, so flat and tiny objects can be clicked
- [x] The cube of objects without a model is 100 units wide
- [x] Only the 12 edges of a box are drawn, without diagonals
- [x] Boxes with no depth, such as those of trees and coins, can still be seen and clicked from the side
- [x] Models without any triangle, such as Flying Carpet and Shifting Sand Pit, get the cube of objects without a model
- [x] Clicking uses the same box as drawing, and tiny objects can still be hit
- [x] Loading a level does not get noticeably slower; the time is measured before and after on the largest level
- [x] Real-ROM verification: `us.json` has the visible bounds of every object model, with the trees, a flame and a Goomba checked by hand. Before and after pictures of the customer's view are compared

## Result

- Building the scene of a level takes 13.6 ms instead of 0.5 ms at worst, once per load or texture edit, not per object edit.
- The original has the margin of 25 units, the 300 unit cube and the diagonals: the pictures and picks recorded from it only match with them. `with_original_boxes` in the viewer tests puts margin and cube back, so the comparison still covers everything else.
- A model that is fully transparent keeps the box of its whole geometry.
