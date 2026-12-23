# 30: HackerSM64 level scripts, objects and collision

**What to build:** Every level of a HackerSM64 ROM parses and lists the same objects, warps, models and collision as its sources, and edits keep the wider command layouts.

**Blocked by:** 29 — Decomp ROM layout and LZ4T decompression

**Status:** completed

- [x] Wide level commands: objects with 32-bit models, 32-bit teleport distances, 16-bit model IDs, model-from-display-list layout, music with reverb
- [x] New commands `0x3C`-`0x3F` described in script dumps
- [x] Macro and special object preset tables found in the ROM; special presets carry their own object length
- [x] Collision with and without a force value on every triangle
- [x] Objects and instant warps written back in the layout they were read from; values that do not fit a retail command are refused
- [x] `quad64-cli inspect`, `list` and `dump --kind levelscript` work for every level
- [x] Real-ROM verification: `rom_verify` area `decomp_levels` compares models, objects, macros, specials, warps and collision of every level with the HackerSM64 C sources and re-reads edited objects
