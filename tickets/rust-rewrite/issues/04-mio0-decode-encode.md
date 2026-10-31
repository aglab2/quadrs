# 04: MIO0 decode/encode including fake-MIO0 path

**What to build:** A developer can decompress any MIO0-compressed segment in a ROM and re-compress it, with the output byte-identical to the original for unmodified data. The fake-MIO0 compatibility shim correctly handles segments that advertise MIO0 headers but contain raw data, matching the behavior of the existing C# implementation.

**Blocked by:** 02 — quad64-core binary I/O primitives

**Status:** ready-for-agent

- [ ] MIO0 decompression producing a `Vec<u8>` from a compressed segment
- [ ] MIO0 compression round-trips cleanly on all vanilla ROM segments
- [ ] Fake-MIO0 detection heuristic matches current Quad64 C# logic
- [ ] Fake-MIO0 path returns raw data without attempting decompression
- [ ] Round-trip tests using ROM fixture data for at least one segment per region
