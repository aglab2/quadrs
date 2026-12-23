# 33: Open decomp ROMs in the editor

**What to build:** `quad64-app` and `quad64-cli` open HackerSM64 ROMs, show every level in the 3D view, and do not apply lists or addresses that are only valid for retail ROMs.

**Blocked by:** 32 — F3DEX2 display lists

**Status:** completed

- [x] ROM kind is reported as `Decomp`
- [x] Bundled behavior names, object combos and "other textures" addresses are not applied to decomp ROMs
- [x] Object names given by the user are stored per decomp ROM, apart from the retail names
- [x] Background images are read through the tile table of the skybox segment
- [x] Switching a background to an image uses the draw function found in the ROM
- [x] Messages about read-only data no longer mention MIO0 only
- [x] App tests open every level and area of the decomp ROM, and compare 18 renders with pictures of the original viewer
- [x] Real-ROM verification: `rom_verify` area `decomp_service` compares all 46 area backgrounds with the retail ROM, the skybox function with the linker symbol, and re-reads an edited object

Note: objects without a name are listed as "Undefined Combo", because the ROM holds no names and behavior addresses change with every build.

Note: a scale node applies to everything after it, like in the original (`GeoScripts.cs`), so a few multi-part models such as the snowman's body in Cool, Cool Mountain have parts at the wrong size.
