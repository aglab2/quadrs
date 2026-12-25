# 61: Coin counter

**What to build:** "Coin Counter" in the File menu opens a window with the most coin value the objects of the open level can give, by area and act. See ADR 0005.

**Blocked by:** 57 — Selected act, 58 — Object categories (behavior lookup)

**Status:** completed

- [x] A bundled table gives the value by behavior and, where the game does so, by behavior parameters
- [x] Coin formations count 5 for lines and 8 for rings and arrows, less the coins that parameter 3 marks as collected
- [x] Objects that spawn others with coins are worked out: groups of Goombas, Boos, Mr. I and Bowser variants, flying bookends, Fire Piranha Plants, big Bullies
- [x] The handoff's values come from HackerSM64. Each one is checked against the retail ROM; those that cannot be confirmed are listed in this ticket
- [x] `!` boxes with contents 5 are settled: HackerSM64 spawns 3 coins, `ObjectCombos_NA.json` says five
- [x] The window has a row per area and a total (only the total if the level has one area), columns for acts 1 to 6, and a breakdown by object. Clicking an object selects it
- [x] Levels without acts have one column, using the act of `game_act`
- [x] Objects not in the table are listed as "not counted", with their number beside the total. Behaviors known to give no coins are in the table with 0
- [x] The window says that values are those of the retail game and that reachability is not judged
- [x] Totals follow edits
- [x] Real-ROM verification: `us.json` has the total and the number not counted per area and act for retail. For each of the 15 courses the best act is compared with the published maximum, and every difference is explained in this ticket

Decided in review: Goombas that give a blue coin when ground-pounded count as 5. Retail confirms it, see below.

Note: the original Quad64 has no such feature.

## Values, checked against the retail ROM

Every place in the retail code that refers to a coin behavior was listed, and every caller of those functions. The hitbox structs with their coin amounts were found in the ROM by their other fields. So a retail behavior outside this table cannot give coins, and is in `ObjectBehaviors.json` with 0. `coins.rs` has the rules that depend on parameters.

| Object | Value | Retail |
|---|---|---|
| Coin formation | 5 for shapes 0 and 1, otherwise 8, less the bits of parameter 3 | `802ABF0C`, `802ABC5C` |
| `!` box | contents 4: 1, 5: **3**, 6: 10 | table at `80330BC4`, scripts `13000964` and `13000984` |
| Breakable box | parameter 2: 1 gives 3, 2 gives 5, otherwise 0 | `802B1738` |
| Hidden breakable box | 0, it is broken without giving coins | no caller of the coin functions |
| Small breakable box, jumping box | 3, 5 | `802F5F00`, hitbox |
| Goomba | 1, huge 5 (blue coin on a ground pound) | attack table `803328F4`, `802FB694` |
| Group of Goombas | 3 plus parameter 2 `>> 2`, times the value of its size, less the killed ones | `802FF214` |
| Boo, also those of the merry-go-round (five) | 5 in level `04`, otherwise 1 | `802AC190` |
| Three courtyard Boos | 3 | `802C3684` |
| Mr. I | 5, large ones a star | `802A6420` |
| Fire Piranha Plant | 1, large 2, or 0 with parameter 3 | `8030CDDC` |
| Flying bookend, its spawner | 5, and 0 because spawned bookends lose their coin | hitbox, `8030C2E8` |
| Bully, big Bullies, big Bully with minions | 1, 0 (star), 3 | `802EB8D4`, `802EBC00` |
| Whomp | **10**: five for standing on it, then five for the ground pound, which resets the count | `802C75FC` |
| Mr. Blizzard | 3, but 0 for the jumping kind and with parameter 3 | `80308050`, `80308984` |
| Wooden post, Chain Chomp | 5 without parameter 3, 5 for the post the Chomp brings along | `80301040`, script `1300478C` |
| Koopa | 5, Koopa the Quick 0 | hitbox; the race check was only read in HackerSM64 |
| Bob-omb, Swoop | 1 | `802E6A8C`, hitbox |
| Fly Guy, Snufit | 2 | hitbox |
| Scuttlebug and its spawner, Skeeter, Spindrift | 3 | hitbox |
| Lakitu, Chuckya, Moneybag, Piranha Plant, Pokey, Bowser puzzle | 5 | hitbox, `802AA000`, `802EE7A0`, `802BE1EC`, `802FDD98`, `802BE79C` |

Not confirmed in retail: Koopa the Quick giving nothing (Bob-omb Battlefield and Tiny-Huge Island only match with 0), Floombas and the parameter that colors a Boo's coin, which exist only in HackerSM64.

## Courses

The best act against the "proven" column of https://edp.org/sm64coin.htm. All 15 agree once the coins found after that page was written are added; the test is `courses_have_the_published_number_of_coins`.

| Course | Counted | Published | Difference |
|---|---|---|---|
| Bob-omb Battlefield | 146 | 146 | |
| Whomp's Fortress | 141 | 141 | |
| Jolly Roger Bay | 104 | 104 | |
| Cool, Cool Mountain | 154 | 154 | |
| Big Boo's Haunt | 151 | 151 | |
| Hazy Maze Cave | 139 | 139 | |
| Lethal Lava Land | 133 | 133 | |
| Shifting Sand Land | 136 | 136 | |
| Dire, Dire Docks | 106 | 106 | |
| Snowman's Land | 127 | 126 | one coin found later, noted on the same page |
| Wet-Dry World | 152 | 152 | |
| Tall, Tall Mountain | 137 | 137 | |
| Tiny-Huge Island | 193 | 191 | the "impossible coin" noted on the page, and a second one found in 2016, the fifth coin of a line that unloads as soon as it loads |
| Tick Tock Clock | 128 | 128 | |
| Rainbow Ride | 146 | 146 | |

HackerSM64's own ROM adds up to 2644 in act 1 of all levels, the same as retail, although its behaviors are found by name.
