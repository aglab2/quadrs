# 39: One geo parser for the retail game and its forks

**What to build:** Geo commands of the retail game and of HackerSM64 forks are read by the same code, which differs only in the parser of each opcode.

**Blocked by:** 38 — Geo commands from the jump table of decomp ROMs

**Status:** completed

- [x] `GeoCommand::parse` takes the format of the game; `parse_decomp` is gone
- [x] `VANILLA` lists the retail commands, `HACKERSM64` only what differs from them, and `ADDITIONS` what several forks add
- [x] Commands that only MA2 has are in `geolayout/ma2.rs`
- [x] Short and long billboards are two parsers of one handler, chosen by its code
- [x] Real-ROM verification: the retail goldens and `cargo test --test forks` are unchanged, and the bytes, descriptions and display lists of every geo layout in the retail ROM and all eight forks are the same as before

Note: how a layout is walked (transforms of nodes, when a branch ends) still differs between the retail game and forks.
