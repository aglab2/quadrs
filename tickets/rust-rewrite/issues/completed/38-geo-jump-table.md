# 38: Geo commands from the jump table of decomp ROMs

**What to build:** Geo opcodes of a HackerSM64 fork are read from `GeoLayoutJumpTable` in its ROM instead of from the size of the table and the data of the commands.

**Blocked by:** 37 — Behavior command lengths from the code of their handlers

**Status:** completed

- [x] Geo commands decode by the name of their handler, so `node_cull` at 0x1F is a culling box and 0x21 is a coin or a culling box depending on the fork
- [x] The length of billboards is read from their handler instead of by counting both encodings
- [x] Calls that return the advanced script pointer (`read_vec3s`) are followed
- [x] Unknown commands have the length of their handler, and commands that contradict their handler are unknown
- [x] Batched materials and level offsets depend on the handlers of the fork
- [x] Real-ROM verification: `cargo test --test forks` compares the tables of all eight forks with their C sources, checks the lengths, and finds the same tables after the names are removed

Note: without names, the known table with the same number of commands is used.
