# 59: JSON export

**What to build:** "Export JSON..." in the File menu writes the objects of the open level, one per line, so that two versions of a hack can be compared with any diff tool. See ADR 0003.

**Blocked by:** None

**Status:** completed

- [x] The rows and the formatter of the golden tests move to `quad64-sm64/src` and are used by both. `us.json` does not change
- [x] Rows have no list index, no ROM address and no `ground`, and are sorted by level, area, placement kind and content
- [x] A dialog has checkboxes for objects (on), warps, levels, areas, collision, level models and ROM addresses, and a choice between the open level (default) and the whole ROM
- [x] Collision is one row per area and level models one row per model, with counts and a hash
- [x] The export contains edits that are not saved yet
- [x] Exporting the whole ROM does not change the open level, area, selection or unsaved edits
- [x] The same ROM gives the same bytes each time; the file holds no path, date or version
- [x] Failures to load a level or write the file are shown, and no incomplete file is left
- [x] Real-ROM verification: exports of the retail ROM equal the rows of `us.json` without the left out fields. The default export of every level is below 100 KB. Moving an object only replaces its own line, apart from the comma after the last line of a section. Rows hold no index, so an inserted object does not change the others

Decided:

- `ground` is left out because it comes from the collision: editing a floor would change the rows of all objects above it.
- Collision and models are hashes, which show what changed but not where. The hash of the collision has the types of the surfaces, unlike the one in `us.json`.
- `name` comes from the object combos, so renaming one changes rows. It stays, as rows are hard to read without it.
- Levels are read from the ROM in memory again, which has all edits, so the open level is not touched. The whole of retail takes less than a second.
