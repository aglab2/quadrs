# 12: Texture format encode/decode

**What to build:** All texture formats currently supported by Quad64 can be decoded from raw ROM bytes into an RGBA pixel buffer and re-encoded back to bytes. A decode→encode round-trip on fixture texture data is byte-identical.

**Blocked by:** 04 — MIO0 decode/encode

**Status:** completed

- [x] All formats present in the current C# `TextureFormats.cs` are implemented
- [x] Decode produces a normalized RGBA `Vec<u8>`
- [x] Encode accepts an RGBA `Vec<u8>` and emits format-specific bytes
- [x] Round-trip identity tests for each format using fixture pixel data
- [x] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM

**Notes:**
- API in `quad64-sm64/src/texture.rs`: `TextureFormat`, `decode_texture`, `encode_texture`, `encode_ci`, `bits_for_format_byte`, `format_to_string`.
- Encoders reproduce the original float/nibble quirks (e.g. white IA4/IA8/I4 wraps to 0 intensity).
- Deviation: the original `encodeTexture` dispatches I8 (0x88) to `encodeI4`; Rust encodes I8 with the `encodeI8` logic so I8 round-trips. CI encoding (unsupported in C#) is provided separately as `encode_ci` with an explicit palette.
- Real-ROM check: `rom_verify --only texture`, golden from `tools/oracle/texture` (segment 0x02 textures from `OtherTextures_NA.json`, every format reinterpretation, short-data path, cross-format encodes).
