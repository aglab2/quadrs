# 20: Save / save-as UI with endian selection + unsaved-change guard

**What to build:** A user can save edits back to the original ROM file or save a copy with a chosen output endianness. If they try to close or open a new ROM with unsaved changes, a confirmation dialog appears. Save operations use the `save` / `save_as` service calls.

**Blocked by:** 19 — Object + warp editing UI

**Status:** ready-for-agent

- [ ] File → Save writes back to the currently open file
- [ ] File → Save As opens a dialog with big-endian / byte-swapped / word-swapped output options
- [ ] Dirty-state indicator clears after a successful save
- [ ] Unsaved-change guard dialog appears on close / open-new when dirty
- [ ] Save errors surfaced to the user as a dialog with the typed error message
