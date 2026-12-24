# 41: Exact geo command lengths from the code of their handlers

**What to build:** The length of a geo command of a HackerSM64 fork is read from the code of its handler for every value of its second byte, instead of from rules that are only checked against the handler.

**Blocked by:** 40 — One level and behavior parser for the retail game and its forks

**Status:** completed

- [x] Handlers are followed with a known second byte, so branches that depend on it have one outcome
- [x] The parser of a handler is the one that agrees with its code for the most values; a command whose length contradicts its parser is unknown
- [x] Whether transforms are compact depends on the handler of the fork, not on whether the data looks like an address
- [x] `break_translation` of MA2 always has a display list
- [x] Real-ROM verification: `cargo test --test forks` checks the form of transforms in all eight forks, and every geo layout in them reads the same as before

Note: the retail game is not traced and still reads only what the original editor does. What fields mean still comes from handler names. `node_camera` of MA2 skips the commands after it when its cache is hit, so it has no single length and the known one is used.
