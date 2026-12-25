# 59: JSON export

**What to build:** "Export JSON..." in the File menu writes the objects of the open level, one per line, so that two versions of a hack can be compared with any diff tool. See ADR 0003.

**Blocked by:** None

**Status:** open

- [ ] The rows and the formatter of the golden tests move to `quad64-sm64/src` and are used by both. `us.json` does not change
- [ ] Rows have no list index, no ROM address and no `ground`, and are sorted by level, area, placement kind and content
- [ ] A dialog has checkboxes for objects (on), warps, levels, areas, collision, level models and ROM addresses, and a choice between the open level (default) and the whole ROM
- [ ] Collision is one row per area and level models one row per model, with counts and a hash
- [ ] The export contains edits that are not saved yet
- [ ] Exporting the whole ROM does not change the open level, area, selection or unsaved edits
- [ ] The same ROM gives the same bytes each time; the file holds no path, date or version
- [ ] Failures to load a level or write the file are shown, and no incomplete file is left
- [ ] Real-ROM verification: exports of the retail ROM equal the rows of `us.json` without the left out fields. The default export of every level is below 100 KB. Inserting, removing or moving one object only adds or removes its own lines

Decide in review:

- `ground` is left out because it comes from the collision: editing a floor would change the rows of all objects above it.
- Collision and models are hashes, which show what changed but not where. The alternative is full data, one line per triangle.
- `name` comes from the object combos, so renaming one changes rows. Proposed: keep it, as rows are hard to read without it.
