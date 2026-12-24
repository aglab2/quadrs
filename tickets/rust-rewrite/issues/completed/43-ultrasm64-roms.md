# 43: UltraSM64 ROMs

**What to build:** ROMs built on UltraSM64, such as Monstrous Manor (`_testing/mm.z64`), open like the HackerSM64 forks do.

**Blocked by:** 38 — Geo jump table

**Status:** completed

- [x] The 16 byte `EXECUTE` is recognized without taking retail ROMs for decomp ROMs
- [x] 8 byte special presets are found and read
- [x] The layouts of `load_model_from_dl` and `create_instant_warp` follow from their lengths, the one of `set_music` from the code of its handler
- [x] The lighting commands of geo layouts and behaviors have names and the right lengths
- [x] Behaviors that are the same as in HackerSM64 are named, though they are linked in reverse
- [x] Real-ROM verification: `cargo test --test forks` compares the command tables and the number of areas, warps and objects with the sources, and an edit survives a save

Note: the original editor cannot open decomp ROMs, so the sources of the hack are the reference. Nothing changes for the retail ROM, so `us.json` has no new records.
