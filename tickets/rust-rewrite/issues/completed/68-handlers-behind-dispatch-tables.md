# 68: Handlers behind dispatch tables

**What to build:** RTYI Demo TWO and That_Time_I_Became_Friends show their geometry. Both are linked with link-time optimization, and removed commands have no handler in their tables.

**Blocked by:** 64

**Status:** completed

- [x] If no geo command length can be read, the handler tables are taken from the code that calls them. Entries may be empty
- [x] The engine then starts at the entry point of the ROM header and ends where the first part that it loads itself starts, so names of courses are found too
- [x] Behavior commands after the known ones keep their length and have no name
- [x] In ROMs with headerless DEFLATE streams, short blocks are unpacked too. Segment 0x02 alone decides the format
- [x] Special objects have the lengths of the retail types if the ROM has no preset table and the next command follows them
- [x] Unit tests for the tables, the short streams and the special objects
- [x] Retail ROM: `us.json` does not change, because nothing of this applies to it. The golden tests, the fork tests and `rom_verify` are green

RTYI: 29 of 31 levels open, 69958 area triangles instead of 0. The scripts of 0C and 18 are cut off in the ROM. That_Time: 29 of 31 levels open, 23785 triangles instead of 0. The scripts of 10 and 1E are cut off. The levels without areas end before any area command.

The table with the entries 0x00-0x0E and 0x63 in both ROMs is the content of exclamation boxes, not the special presets.

No other hack in the collection changed.
