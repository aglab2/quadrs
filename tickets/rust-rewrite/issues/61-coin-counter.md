# 61: Coin counter

**What to build:** "Coin Counter" in the File menu opens a window with the most coin value the objects of the open level can give, by area and act. See ADR 0005.

**Blocked by:** 57 — Selected act, 58 — Object categories (behavior lookup)

**Status:** open

- [ ] A bundled table gives the value by behavior and, where the game does so, by behavior parameters
- [ ] Coin formations count 5 for lines and 8 for rings and arrows, less the coins that parameter 3 marks as collected
- [ ] Objects that spawn others with coins are worked out: groups of Goombas, Boos, Mr. I and Bowser variants, flying bookends, Fire Piranha Plants, big Bullies
- [ ] The handoff's values come from HackerSM64. Each one is checked against the retail ROM; those that cannot be confirmed are listed in this ticket
- [ ] `!` boxes with contents 5 are settled: HackerSM64 spawns 3 coins, `ObjectCombos_NA.json` says five
- [ ] The window has a row per area and a total, columns for acts 1 to 6, and a breakdown by object. Clicking an object selects it
- [ ] Levels without acts have one column, using the act of `game_act`
- [ ] Objects not in the table are listed as "not counted", with their number beside the total. Behaviors known to give no coins are in the table with 0
- [ ] The window says that values are those of the retail game and that reachability is not judged
- [ ] Totals follow edits
- [ ] Real-ROM verification: `us.json` has the total and the number not counted per area and act for retail. For each of the 15 courses the best act is compared with the published maximum, and every difference is explained in this ticket

Decide in review: Goombas that give a blue coin when ground-pounded. ADR 0005 defines the value as the most an object can give, so the proposal is to count that coin if the retail ROM confirms it.

Note: the original Quad64 has no such feature.
