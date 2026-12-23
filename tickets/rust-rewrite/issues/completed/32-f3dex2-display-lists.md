# 32: F3DEX2 display lists

**What to build:** Display lists of ROMs that use an F3DEX2-family microcode (F3DEX2, F3DZEX) build the same textured models as Fast3D ones.

**Blocked by:** 31 — HackerSM64 geo layouts and behavior scripts

**Status:** completed

- [x] Microcode detected from its name in the ROM; other microcodes are reported as unsupported
- [x] F3DEX2 commands decoded: 32-vertex buffer, two-triangle commands, combined geometry mode, light colors and light structures
- [x] Models, textures, lights and fog built from F3DEX2 display lists
- [x] Display list dumps describe F3DEX2 commands
- [x] The same display list drawn at several places is kept for decomp ROMs
- [x] Fast3D ROMs are decoded as before
- [x] Real-ROM verification: `rom_verify` area `decomp_fast3d` compares every display list of every level with the HackerSM64 C sources, and the triangles of every area with the retail ROM
