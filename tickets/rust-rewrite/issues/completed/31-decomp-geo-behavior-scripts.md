# 31: HackerSM64 geo layouts and behavior scripts

**What to build:** Geo layouts and behavior scripts of a HackerSM64 ROM decode command by command like its sources, including display lists attached to transform nodes.

**Blocked by:** 30 — HackerSM64 level scripts, objects and collision

**Status:** completed

- [x] Geo command lengths depend on the parameter byte; display lists attached to `0x10`-`0x12`, `0x14` and `0x1D` are found
- [x] Children of translated nodes are offset with them
- [x] Branches that do not return end the layout
- [x] Behavior opcodes of HackerSM64, including the inserted `OR_LONG` and 4-byte native calls
- [x] Retail ROMs keep the original command tables, quirks included
- [x] Real-ROM verification: `rom_verify` area `decomp_scripts` compares every geo layout reachable from every level and every behavior script with the HackerSM64 C sources

Note: node rotation is decoded and shown in dumps but not applied in the viewer, like in the original.
