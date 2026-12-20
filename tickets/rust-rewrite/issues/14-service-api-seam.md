# 14: quad64-sm64 service API seam

**What to build:** `quad64-sm64` exposes a single high-level `RomService` (or equivalent) that the UI and CLI can call without touching binary parsing internals. A developer can open a ROM, switch levels and areas, list and edit objects and warps, generate script dumps, perform texture operations, and save — all through this API.

**Blocked by:** 13 — ROM mutation rules; 09 — GeoLayout parsing; 10 — Fast3D parsing; 11 — Behavior script parsing; 12 — Texture format encode/decode

**Status:** ready-for-agent

- [ ] `open_rom(path)` → `RomSession`
- [ ] `rom_metadata(session)` → region, format, title, CRC
- [ ] `load_level(session, level_id)` and `load_area(session, area_id)`
- [ ] `list_objects / edit_object / list_warps / edit_warp` operations
- [ ] `texture_decode / texture_encode` operations
- [ ] `dump_levelscript / dump_geolayout / dump_fast3d / dump_behavior` operations
- [ ] `save(session)` and `save_as(session, path, endian)` operations
- [ ] All operations return typed `Result`; no panics on bad input
- [ ] Integration test exercises the full open→edit→save→reopen cycle
- [ ] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
