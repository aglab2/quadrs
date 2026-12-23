# 29: Decomp ROM layout and LZ4T decompression

**What to build:** A HackerSM64 ROM is recognized without fixed addresses. The level script segment, its entry point and segment 0x02 are discovered from the ROM itself, and LZ4T-compressed segments are unpacked wherever MIO0 ones are.

**Blocked by:** 04 — MIO0 decode/encode; 06 — Segment bank management

**Status:** completed

- [x] Level script segment `0x15` and its entry point found from the `EXECUTE` command that loads it
- [x] Segment `0x02` found from the `load_segment_decompress` call in the boot code
- [x] LZ4T blocks unpacked in all four variants (3/4 byte matches, long/short offsets)
- [x] Unsupported compression formats are reported as errors
- [x] Retail ROMs keep the original detection path
- [x] Real-ROM verification: `rom_verify` area `decomp` compares every LZ4T block with the file HackerSM64 packed and the layout with the linker symbols, and fails on a corrupted ROM

Note: the original C# code cannot open decomp ROMs, so golden data comes from the HackerSM64 build (`tools/oracle/decomp`).
