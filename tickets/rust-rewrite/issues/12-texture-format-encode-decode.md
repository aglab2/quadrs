# 12: Texture format encode/decode

**What to build:** All texture formats currently supported by Quad64 can be decoded from raw ROM bytes into an RGBA pixel buffer and re-encoded back to bytes. A decode→encode round-trip on fixture texture data is byte-identical.

**Blocked by:** 04 — MIO0 decode/encode

**Status:** ready-for-agent

- [ ] All formats present in the current C# `TextureFormats.cs` are implemented
- [ ] Decode produces a normalized RGBA `Vec<u8>`
- [ ] Encode accepts an RGBA `Vec<u8>` and emits format-specific bytes
- [ ] Round-trip identity tests for each format using fixture pixel data
- [ ] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
