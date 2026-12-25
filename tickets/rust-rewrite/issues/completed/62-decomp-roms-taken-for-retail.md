# 62: Decomp ROMs taken for retail

**What to build:** Eight hacks have code at the place where retail loads segment 0x02 and were read as retail ROMs. They open as what they are.

**Blocked by:** None

**Status:** completed

- [x] A ROM counts as retail only if the location of its scripts is valid too
- [x] F3DEX 1.x, used by two of them, is decoded
- [x] Unit tests for both
- [x] Retail ROM: `us.json` does not change, because nothing of this applies to it. The golden tests, the fork tests and `rom_verify` are green

CCCSA v0, The Con-troll-er, SS4ESA (two versions), Randomizer v0.5.1, SR11SA1.2, Sonic4.2 and Mario 64 Sonic Edition Plus open with 31 levels each. Level 14 of The Con-troll-er still fails.

Note: `orig` is not in this checkout, so this was not compared with the C# code. The original editor does not open decomp ROMs.
