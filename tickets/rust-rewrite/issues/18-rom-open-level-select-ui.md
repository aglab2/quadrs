# 18: ROM open + level/area selection UI

**What to build:** A user opens a ROM file through a dialog, sees ROM metadata (title, region, format), then selects a level and area from a list. The selected level/area loads and the object/warp counts are displayed in a status area.

**Blocked by:** 28 — main window panel composition

**Status:** ready-for-agent

- [ ] File-open dialog filters for `.z64`, `.v64`, `.n64`
- [ ] ROM info panel shows title, region, format after opening
- [ ] Level selector populated from `list_levels`; area selector updates on level change
- [ ] Selecting a level+area calls `load_level` / `load_area` and shows object/warp counts
- [ ] Matches the `SelectLevelForm` + `ROMInfoForm` behavior of the current C# application
