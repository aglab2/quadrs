# 77: Undo and redo

**What to build:** Object and warp edits can be undone and redone.

**Blocked by:** None

**Status:** completed

- [x] Ctrl+Z undoes, Ctrl+Shift+Z and Ctrl+Y redo. The Controls dialog lists them
- [x] A whole drag is one step, together with "keep on ground". A drag that ends where it began is no step
- [x] The selection and camera stay when the edit was in the current level and area. Otherwise its level and area are loaded
- [x] Undo still works after a save and marks the ROM as changed
- [x] Text fields keep their own undo, and nothing is undone during a drag
- [x] Real-ROM verification: for every kind of object and warp, undo restores the ROM byte by byte

## Result

- The keys 0 to 7 no longer switch the area.
- `history.rs` keeps the old and new value of every changed byte. After a step the level is parsed again, which takes a few milliseconds.
- `RomSession::finish_edit` ends a step. Without it, all edits in one area are one step.
- Nothing is added to `us.json`, since the expected result of an undo is the ROM itself.
- Texture and sky edits are not undone.
- The ROM stays marked as changed when everything is undone.
