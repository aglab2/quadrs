# 82: Draw coin formations

**What to build:** A coin formation is drawn as the coins it creates. Today it is an empty box, because the object has no model.

**Blocked by:** None

**Status:** completed

Retail has 155 formations. Parameter 2 has the shape in its lower three bits and `10` for "flying", parameter 3 marks collected coins.

- [x] Horizontal and vertical lines have 5 coins, horizontal rings, vertical rings and arrows 8, at the offsets of the retail code
- [x] Formations turn with the rotation of the object
- [x] Coins of horizontal shapes without the flying bit drop to the ground one by one, by the rule of the game: from 300 units above, and a coin without ground is left out
- [x] Coins marked in parameter 3 are left out. The number of coins drawn is what the coin counter expects, except for those without ground
- [x] A formation stays one object. Its box is around all coins, and clicking any coin selects it
- [x] Moving it or editing its parameters updates the coins at once, and coins are gray outside the selected act
- [x] "Draw Object Models" also turns the coins off
- [x] Decomp ROMs work when the behavior is recognized
- [x] Real-ROM verification: `us.json` has the coin positions of every formation, with one of each shape checked by hand, and a rendered view is reviewed

Not part of this: other objects that create objects, such as groups of Goombas.

## Result

- `RomSession::formation_coins` gives the places of the coins. The arrow table is byte for byte in the retail ROM, and the coins of the arrow in Whomp's Fortress lie on the arrow of the terrain.
- The ground is found by the same code as for invisible walls, with the rules that the ROM has. Solid objects of the selected act count as ground; without a selected act these are the ones of act 1.
- All 155 formations of retail keep all of their coins. HackerSM64 has the same numbers.
- The object keeps its usual box at its own position, where the gizmo is. The box around the coins is a separate orange one, aligned with the axes of the world; both are yellow when selected. Clicks are tested against the single coins, so objects inside a ring can still be selected.
- Coins move as soon as anything in the level is edited, also when the ground below them moves. Finding them takes 4 ms at most.
