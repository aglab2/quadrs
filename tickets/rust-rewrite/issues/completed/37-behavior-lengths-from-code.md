# 37: Behavior command lengths from the code of their handlers

**What to build:** The length of every behavior command of a HackerSM64 fork is read from the MIPS code of its handler, so forks without handler names are recognized by what their code does.

**Blocked by:** 36 — Command tables from the symbols of decomp ROMs

**Status:** completed

- [x] Every path through a handler is followed to find how far it advances the script, with absolute and `$gp` relative access to the script pointer
- [x] Packed and wide native calls are told apart by the handler instead of by counting both encodings
- [x] Without names, the known table that fits the lengths best is used; commands that contradict it stay unknown
- [x] Unknown commands have the length of their handler
- [x] Real-ROM verification: `cargo test --test forks` checks the lengths of all eight forks, and finds the same tables after the names are removed from the ROMs

Note: `call`, `return`, `goto`, `end_loop`, `break`, `break_unused` and `deactivate` never advance the script by a fixed amount, so their lengths come from the known commands. Without names, commands after 0x37 are not found.
