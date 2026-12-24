# 45: Course names from the ROM

**What to build:** Levels and warps are shown with the course names of the ROM.

**Blocked by:** 44 — Levels from the ROM

**Status:** completed

- [x] The table of course names is found in segment 0x02, or in the first translation of ROMs that keep their texts in segment 0x1B
- [x] Texts in the encoding of the game, Japanese included, and in ASCII are read
- [x] Names in capitals are shown as titles, such as "Azure Abyss"
- [x] Courses without a name are shown by number, levels without a course as such. Names of the debug level select are not used
- [x] Warps are listed with the name of the level they lead to
- [x] Real-ROM verification: `us.json` has the names of retail, `cargo test --test forks` compares them with the sources of every fork

Note: the original names came from a table, so the `label` of `levels` and the `name` of `warps` in `us.json` changed on purpose. Of the two long tables of texts the shorter one has the courses, the other one the acts. Texts in segment 0x19, as in retail EU, are not read and leave the courses numbered; there is no such ROM to test with.
