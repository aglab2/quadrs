# The coin counter reports the coin value objects can give, not what is reachable

The coin counter adds up the most coin value each object can give once, for the open level and its areas, per act and per object. It covers coins, formations, enemies and boxes, using a table keyed by behavior and, where the game does so, behavior parameters. Whether the coins can be reached is not judged.

Objects whose behavior is not in the table are listed as "not counted" instead of counting as zero, because hacks add behaviors and a total that silently misses them would look exact.

**Considered options**

- *Counting coins instead of value*: rejected, the 100 coin star depends on value, where a red coin is 2 and a blue coin is 5.
- *Reading the amounts from the behavior code in the ROM*: rejected, most amounts are set in native code.
- *Totals for the whole ROM*: rejected, only the open level is of interest.

**Consequences**

- Coin formations are one object but several coins: 5 for lines, 8 for rings and arrows, less the coins that behavior parameter 3 marks as already collected.
- Enemies that respawn count once.
- Macro and special objects count in every act.
- The amounts are those of the retail game, so a hack that changes a known behavior gets a wrong total.
- A Whomp counts 10: standing on it gives up to five coins, and the ground pound sets the count back to five before it pays out. Whomp's Fortress only reaches its published 141 that way.
- A huge Goomba counts 5, the blue coin of a ground pound, because that is the most it can give.
- A Boo's coin is blue in Big Boo's Haunt and yellow elsewhere in retail. HackerSM64 decides by behavior parameter 1 instead, so decomp ROMs use that rule.
