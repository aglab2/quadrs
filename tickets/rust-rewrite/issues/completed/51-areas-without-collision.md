# 51: Areas without collision

**What to build:** Levels with an area that has no collision open, such as two courses of Mario Adventure.

**Blocked by:** None

**Status:** completed

- [x] A terrain command with a null address leaves the collision of its area empty. Before, levels `12` and `1C` of `ma-opt.z64` failed with "The ROM refers to segment 0x00"
- [x] Addresses in other segments that are not loaded are still errors
- [x] Real-ROM verification: `cargo test --test forks` opens both levels, and checks that all 25 solid colors of the ROM repeat, although the masks of their 16x2 tiles are too large. `us.json` does not change
