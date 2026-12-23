# 34: Compression formats of decomp ROMs behind a trait

**What to build:** HackerSM64 ROMs built with `COMPRESS=mio0`, `yay0` and `gzip` open like the LZ4T ones. Segment loading and ROM detection only know the `Compressor` trait and its registry, not the formats.

**Blocked by:** 33 — Open decomp ROMs in the editor

**Status:** completed

- [x] `Compressor` trait with one implementation per format in `src/compression`, looked up through `COMPRESSORS`
- [x] MIO0 (including fake MIO0) and LZ4T moved behind the trait, retail behavior unchanged
- [x] Yay0 blocks unpacked
- [x] DEFLATE blocks (`COMPRESS=gzip`, `LDFT` header) unpacked
- [x] RNC1, RNC2 and uncompressed ROMs are reported as unsupported
- [x] Real-ROM verification: `rom_verify` area `decomp_compression` compares every packed block of four HackerSM64 builds with the file that was packed, opens every level, and fails on corrupted ROMs

Note: the original C# code cannot open decomp ROMs, so golden data comes from the HackerSM64 builds (`tools/oracle/decomp/build_variants.sh`).
