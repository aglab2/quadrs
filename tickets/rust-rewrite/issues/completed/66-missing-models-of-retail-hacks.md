# 66: Missing models of retail-based hacks

**What to build:** Display lists stopped early or were missing in most hacks.

**Blocked by:** None

**Status:** completed

- [x] Constant `dma_read` calls of NA ROMs are followed, so that display lists, geo layouts and behaviors that hacks copy to RAM are found. This data is read-only
- [x] A list in RAM is only shown if it can be read to its end. Otherwise the game fills that place later, and it counts as a null pointer as before
- [x] `G_LOADTILE` is decoded for Fast3D
- [x] A no-op with a payload is skipped if the list goes on to a valid end
- [x] Unit tests for the loads and the no-ops
- [x] Retail ROM: `us.json` does not change, because nothing of this applies to it. The golden tests, the fork tests and `rom_verify` are green

Over the 335 different hacks at hand, lists that stop early went from 73,282 to 22,784. Captain Falcon 64 went from 5,528 to 10.

The rest are lists that the game builds or loads while it runs, and data that is no list.

Note: `orig` is not in this checkout, so this was not compared with the C# code. 
