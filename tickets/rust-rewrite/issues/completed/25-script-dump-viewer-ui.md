# 25: Script dump viewer UI

**What to build:** A user can open a script dump panel with tabs for LevelScript, GeoLayout, Fast3D, and Behavior scripts. Each tab shows a human-readable dump for the currently loaded level/area, matching the output of the current `ScriptDumps` form.

**Blocked by:** 28 — main window panel composition; 18 — ROM open + level/area selection UI; 05 — LevelScript parsing; 09 — GeoLayout parsing; 10 — Fast3D parsing; 11 — Behavior script parsing

**Status:** completed

- [x] Four dump tabs: LevelScript, GeoLayout, Fast3D, Behavior
- [x] Each tab populated by calling the corresponding `dump_*` service operation
- [x] Dump text is scrollable and copyable
- [x] Output matches snapshot tests from ticket 15
