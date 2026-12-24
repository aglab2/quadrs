# 36: Command tables from the symbols of decomp ROMs

**What to build:** Level and behavior opcodes of a HackerSM64 fork are read from the jump tables in its ROM instead of being guessed from command lengths and handler sizes.

**Blocked by:** 31 — HackerSM64 geo layouts and behavior scripts

**Status:** completed

- [x] The symbol map appended to the ROM is found and parsed; damaged maps are ignored
- [x] `LevelScriptJumpTable` and `BehaviorCmdTable` are found as pointers to `level_cmd_*` and `bhv_cmd_*` functions, also when the map has no data symbols
- [x] Commands decode by the name of their handler and keep their own opcode when saved
- [x] Script dumps show the handler name of commands that are not understood
- [x] ROMs whose map has no static functions use the known tables
- [x] Real-ROM verification: `cargo test --test forks` compares the tables of all eight forks with their C sources

Note: names do not tell whether native calls are packed into one word, so that is still counted from the scripts. Commands with an unknown behavior handler are assumed to be 4 bytes long. Geo commands are still told apart by the size of their table.
