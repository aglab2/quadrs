# 11: Behavior script parsing + combo/preset mapping

**What to build:** Given a behavior pointer, the parser returns a typed behavior script. The library also loads the `BehaviorNames.json` and `ObjectCombos_*.json` data files and can map a behavior pointer to a human-readable name and to the matching combo preset list for any region.

**Blocked by:** 06 — Segment bank management

**Status:** ready-for-agent

- [ ] All behavior script commands handled by the current C# `BehaviorScripts.cs` are parsed
- [ ] Unknown commands preserved
- [ ] `BehaviorNames.json` loaded and queryable by behavior pointer
- [ ] `ObjectCombos_<REGION>.json` loaded and queryable; correct file selected per `RomDescriptor` region
- [ ] Tests verify name and combo lookups for at least one object per region
- [ ] Real-ROM verification: `rom_verify` check added for this ticket's output, compared with golden data from the original C# code (`docs/real-rom-testing.md`), and shown to fail on a corrupted ROM
