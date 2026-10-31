# 03: ROM format detection + region identification

**What to build:** Given a file path, the library detects whether the ROM is `.z64` (big-endian), `.v64` (byte-swapped), or `.n64` (word-swapped), byte-normalizes it to big-endian in memory, then identifies the region (NA / EU / JP / JS / IQue) and whether it is a vanilla or extended ROM. A caller receives a typed `RomDescriptor` value with all of this information.

**Blocked by:** 02 — quad64-core binary I/O primitives

**Status:** ready-for-agent

- [ ] `.z64` / `.v64` / `.n64` format detection and in-memory normalization to big-endian
- [ ] Region detection for NA, EU, JP, JS, IQue based on ROM header bytes
- [ ] Vanilla vs extended ROM flag derived from ROM size / header checksum heuristic matching current Quad64 behavior
- [ ] `RomDescriptor` struct exposed as the result
- [ ] Tests covering all three format types and all five regions using fixture byte sequences
