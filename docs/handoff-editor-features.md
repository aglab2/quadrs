# Handoff: customer feature requests

State on 2026-12-25. The design is agreed with the user and written down. **Nothing is implemented, no tests were run, nothing is committed.** The user asked for no implementation tickets yet.

New, untracked files in `quadrs-work`: `GLOSSARY.md`, `docs/adr/0002` to `0005`, `tickets/rust-rewrite/issues/47-isometric-camera.md` and this file. `git status` also shows a change to `AGENTS.md` and deleted files in `.claude/skills`; those are not from this work, leave them out of commits.

Read the ADRs first. They hold the decisions and the rejected options, this file only holds what they leave out.

| Request | Where it went |
|---|---|
| Sorting, search, arrow keys | ADR 0002, object browser |
| CSV export, ROM comparison | ADR 0003, JSON export |
| Floor types, steepness | ADR 0004, collision overlay |
| Coin counter | ADR 0005 |
| Isometric camera | no ADR, ticket 55 |

The order I suggested, not confirmed by the user: object browser, JSON export, collision overlay, coin counter. Isometric is independent.

## Look at this first: merge before starting

**Build in `~/Documents/git/quadrs`**, the checkout that is further along (confirmed by the user). This file was written in `~/Documents/git/quadrs-work`, and its code pointers are to the code there, at `7db3653`.

The two histories split after `098d534`. When I looked:

- `quadrs` had six commits that were not pushed, tickets 46 to 51 about rendering, and ticket 52 not committed. Its own `HANDOFF.md` says ticket 52 is committed. Check `git status` first and do not lose that work.
- `origin/master` is at `7db3653` and has what `quadrs` lacks: invisible walls, a fix for course names, and finding solid objects whose behaviors are in main memory. `quadrs` had not fetched it.

Merge `origin/master` into `quadrs` before starting. ADR 0002 and 0004 build on `quad64-sm64/src/invisible_walls` and `quad64-app/src/viewer/walls.rs`, which only exist after that. I did not try the merge. Both sides changed these files: `viewer/gpu.rs`, `viewer/shader.wgsl`, `quad64-app/tests/viewer.rs`, `quad64-sm64/src/lib.rs`, `quad64-sm64/src/service.rs`, `quad64-sm64/tests/forks.rs`, `docs/real-rom-testing.md` and `ROMs/golden/us.json`. Regenerate `us.json` after the merge and review its diff instead of resolving it by hand. The merge brings two different tickets 46. Ticket 47 of this work also clashes with "translucent surfaces" and needs a new number, 53 if it is still free.

Then run all tests and `rom_verify`, so that failures from the merge are not mistaken for failures of new work.

## Setup

- `orig/`, which `AGENTS.md` says to cross-reference, is missing from both checkouts. The new features go beyond the original as far as is known, but that could not be checked.
- `quadrs` has `ROMs/baserom.us.z64` and, in `_testing`, the decomp ROMs and the HackerSM64 sources. `quadrs-work` has neither, and without a ROM the real-ROM tests **skip and look green**.
- `asa.z64` in the root of `quadrs-work` is a large retail-based hack, useful for a second look.

## Object browser (ADR 0002)

- The list is `quad64-app/src/panels/object_list.rs`, grouped by placement kind. `RomSession::list_objects` takes an area id, so searching all areas of the level is a loop over `LoadedLevel::area_ids`.
- `ObjectData::set_act_mask` in `quad64-sm64/src/level.rs` sets `all_acts` only for `0x1F`. `0x3F` has to be handled where objects are grouped. Do not change what is written back to the ROM.
- `is_in_act` in `invisible_walls/objects.rs` is private but is the test that graying out needs.
- `WallOverlay::act` in `viewer/walls.rs` is an act the user picks already. Replace it with the selected act. Its `game_act` uses act 1 for courses outside `MAIN_COURSES` and 0 without a course; keep that.
- Object boxes and models are built in `frame_for` in `viewer/view.rs`. Boxes have a color per object, `Draw` has only a model and a transform, so graying out models needs a new field there and in the shader.
- `panels/viewport.rs` uses the arrow keys to fly when the 3D view has focus.

**Open:** the categories and their members. Suggested to the user, who did not object: Coins, Stars, Containers, Enemies, 1-Ups & Caps, Signs & NPCs, Warps & Doors, Platforms & Scenery, Other. Which behavior goes where is not worked out. Behavior addresses are only fixed in retail-based ROMs. Decomp builds move them, so the table also needs the names from `session.behavior_names()`, some of which are guesses. `0x13002A48` is shared by many static objects and must be scenery.

## JSON export (ADR 0003)

- The rows are `ObjectRow` and `WarpRow` in `quad64-sm64/tests/golden/placement.rs`, the formatter is in `format.rs` beside it. Both have to move into `quad64-sm64/src`.
- Leave out of the export: the index in `id`, and `rom`. Whether to keep `ground` is open. It is derived from collision, so a change of the floor would show up as a change of the object.
- Measured on retail with default JSON spacing: 2736 objects, 440 KB without index, address and ground; largest level 25 KB. `asa.z64` has 4803 objects. No level has more than 160 objects in either.
- Agreed UI: an item in the File menu (`quad64-app/src/menu.rs`) with checkboxes. Objects of the open level are the default.
- Collision as a hash per area was agreed first; the user then said collision and level models are opt-in because they are large. Whether opting in gives the hash or the full data is not settled.

## Collision overlay (ADR 0004)

- `Surface` and `CollisionEngine` in `invisible_walls` already compute normals, tell floors from walls and place solid objects, but are mostly private to that module.
- `CommandKind::TerrainType` is parsed in `levelscript.rs` and dropped by `level.rs`.
- The collision map is drawn by `SceneModel::from_collision` in `viewer/scene.rs`, behind the setting `render_collision_map`.

The effects used for the counts in the ADR. This was a prototype to estimate the number of colors, not a reviewed list:

| Effect | Collision types |
|---|---|
| Burning | `01` |
| Death | `0A` |
| Vertical wind | `38` |
| Horizontal wind | `2C` |
| Slow | `09` |
| Hard | `30` |
| Flowing water | `0E` |
| Quicksand | `21`-`27`, `2D` |
| Super slippery | `07` |
| Very slippery | `13`, `2E`, `36`, `73`, `74`, `75`, `78` |
| Slippery | `14`, `2A`, `35`, `79` |
| Not slippery | `15`, `37`, `7A` |
| Warp | `1B`-`1E`, `2F`, `32`, `D3`-`FD` |
| Default | everything else |

`35`, `36` and `37` are also hard, so one effect per type loses something. Vertical wind also kills at the bottom.

The slope limits come from `mario_get_floor_class`, `mario_floor_is_slippery` and `mario_floor_is_steep` in `src/game/mario.c` of HackerSM64 (`f172c45c`). They were checked against the retail code in ticket 60, see the ADR. HackerSM64 also has `JUMP_KICK_FIX`, which stops steep jumps on type `15`; the ADR ignores it.

## Coin counter (ADR 0005)

Read from the same HackerSM64 sources, by searching, not by playing. **Every value was checked against retail in ticket 61, which corrects some of them.** A value is what the coins are worth, a blue coin being 5.

| Object | Value | Source |
|---|---|---|
| Yellow, red, blue coin | 1, 2, 5 | `coin.inc.c`, `moving_coin.inc.c`; red not looked up |
| Coin formation | 5 line, 8 ring, 8 arrow | `coin.inc.c`; parameter 2 `& 7` is the shape, bits of parameter 3 remove coins |
| `!` box | contents 4: 1, 5: see below, 6: 10 | `exclamation_box.inc.c`, parameter 2 |
| Breakable box | parameter 2: 0, 3 or 5 | `breakable_box.inc.c` |
| Small breakable box | 3 | `breakable_box_small.inc.c` |
| Goomba, Swoop | 1 | hitbox |
| Bob-omb | 1 | `bobomb.inc.c` |
| Fly Guy, Snufit | 2 | hitbox |
| Scuttlebug, Skeeter, Spindrift | 3 | hitbox |
| Mr. Blizzard | 3, none if parameter 3 is set | `mr_blizzard.inc.c` |
| Lakitu, Moneybag, Chuckya, Whomp | 5 | hitbox or behavior; Whomp also drops single coins when stood on |
| Wooden post | 5 | `chain_chomp.inc.c` |
| Bowser puzzle | 5 | `bowser_puzzle_piece.inc.c` |
| Koopa, Pokey head, flying bookend | 5, one blue coin | loot of -1 |
| Piranha Plant, Mr. I | 5, one blue coin | a large Mr. I gives a star instead |
| Bully | 1 | `bully.inc.c`, big ones not checked |
| Fire Piranha Plant | 0, 1 or 2 | depends on its kind, not worked out |

Known traps:

- `!` box contents 5: HackerSM64 spawns 3 coins, `ObjectCombos_NA.json` says "Five Coins". Check with the behavior script in the retail ROM.
- Some objects spawn others that carry the coins: groups of Goombas, boos with a coin inside, Mr. I and Bowser variants, flying bookend spawners. These were not looked up.
- `oNumLootCoins` in `behavior_data.c` is not proof that coins drop. Bowser has 50.
- Huge Goombas may give a blue coin when ground-pounded, which would make the value depend on the attack.

Agreed UI: a window opened from the File menu, one row per area of the open level, columns for acts 1 to 6, and a breakdown by object. A good final check is the known maximum number of coins of each retail course.

## Isometric camera (ticket 55)

One more camera mode, nothing else. `viewer/camera.rs` has the modes and the projection. These assume perspective: `Ray::through` in `picking.rs`, the size of gizmos in `gizmo.rs:52`, and `depth_offset` in `view.rs`, used by `strip_vertex` in `shader.wgsl` for walls. Top, Front and the other fixed views stay in perspective.
