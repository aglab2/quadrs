# 69: Remove the grid

**What to build:** The "Grid" checkbox and its size field below the 3D view are gone, with the lines they draw over the picture.

**Blocked by:** None

**Status:** completed

- [x] The checkbox, the size field, `ViewportState::grid`, `grid_size` and `viewport::grid` are removed
- [x] The floor shown while no ROM is open (`floor_grid` in `view.rs`) stays
- [x] The controls still fit on their rows at 1280x800
