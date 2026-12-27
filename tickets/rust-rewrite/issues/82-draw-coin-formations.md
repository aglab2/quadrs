# 82: Draw coin formations

**What to build:** A coin formation is drawn as the coins it creates. Today it is an empty box, because the object has no model.

**Blocked by:** None

**Status:** open

Retail has 155 formations. Parameter 2 has the shape in its lower three bits and `10` for "flying", parameter 3 marks collected coins.

- [ ] Horizontal and vertical lines have 5 coins, horizontal rings, vertical rings and arrows 8, at the offsets of the retail code
- [ ] Formations turn with the rotation of the object
- [ ] Coins of horizontal shapes without the flying bit drop to the ground one by one, by the rule of the game: from 300 units above, and a coin without ground is left out
- [ ] Coins marked in parameter 3 are left out. The number of coins drawn is what the coin counter expects, except for those without ground
- [ ] A formation stays one object. Its box is around all coins, and clicking any coin selects it
- [ ] Moving it or editing its parameters updates the coins at once, and coins are gray outside the selected act
- [ ] "Draw Object Models" also turns the coins off
- [ ] Decomp ROMs work when the behavior is recognized
- [ ] Real-ROM verification: `us.json` has the coin positions of every formation, with one of each shape checked by hand, and a rendered view is reviewed

Not part of this: other objects that create objects, such as groups of Goombas.
