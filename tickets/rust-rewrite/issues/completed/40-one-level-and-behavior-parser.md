# 40: One level and behavior parser for the retail game and its forks

**What to build:** Level and behavior commands of the retail game and of HackerSM64 forks are read by the same code, which differs only in the parser of each opcode, like geo commands since ticket 39.

**Blocked by:** 39 — One geo parser for the retail game and its forks

**Status:** completed

- [x] `LevelScriptCommand::parse` and `BehaviorFormat::parse` serve every game; `parse_decomp`, `decode_behavior_command` and `CommandTable` are gone
- [x] The retail commands are in `VANILLA`, and `HACKERSM64` lists only what differs from them
- [x] Commands that only MA2 or Star Road has are in their own lists
- [x] Packed and wide addresses are two parsers of one handler, chosen by its code
- [x] Dialects supply three formats instead of six methods about commands
- [x] Real-ROM verification: the retail goldens are unchanged, `cargo test --test forks` passes, and level scripts, behavior scripts and every opcode with varied bytes and lengths decode, describe and save the same as before in the retail ROM and all eight forks

Note: when a behavior script ends and whether it follows visited calls still differs between the retail game and forks.
