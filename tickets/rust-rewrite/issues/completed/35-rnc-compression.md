# 35: RNC compression of decomp ROMs

**What to build:** HackerSM64 ROMs built with `COMPRESS=rnc1` and `rnc2` open like the others, through the `Compressor` trait.

**Blocked by:** 34 — Compression formats of decomp ROMs behind a trait

**Status:** completed

- [x] RNC method 1 (Huffman tables) and method 2 blocks unpacked
- [x] Unpacked data is checked against the checksum in the header
- [x] Blocks protected with a key are reported as unsupported
- [x] LZ4T, Yay0 and RNC share one bounds-checked output buffer
- [x] Real-ROM verification: `rom_verify` area `decomp_compression` compares every packed block of the `rnc1` and `rnc2` builds with the file that was packed, opens every level, and fails on corrupted ROMs

Note: ported from `tools/rncpack.c` of HackerSM64. Uncompressed ROMs (`COMPRESS=uncomp`) have no header to recognize and are still reported as unsupported.
