# 44: Levels from the ROM

**What to build:** The level list comes from the ROM instead of a table of retail levels, in the order of the save file.

**Blocked by:** 43 — UltraSM64 ROMs

**Status:** completed

- [x] Levels are the ones that the startup script jumps to, there are no "extra" levels
- [x] The course of a level is read from the table that `lvl_set_current_level` indexes, found through the act select script
- [x] Levels are sorted by course, the ones without a course are last
- [x] `LEVEL_IDS` is gone from the library, the app and `rom_verify`
- [x] Real-ROM verification: `us.json` has the courses of retail, `cargo test --test forks` compares levels and courses with the sources of every fork

Note: the `levels` records of `us.json` got a `course` and are now in the order of the list. The tests keep the order of the original Quad64 in `tests/support/levels.rs`, so that the other records did not move. PJ74, MA2 and Star Road have added levels, which the fork test now opens as well.
