# 72: Controls dialog

**What to build:** "Controls" in the File menu opens a small dialog that lists all mouse and key combinations. The customer asked for keys to move the camera up and down, and probably did not know that Shift+drag does it: only the tooltip of the camera modes mentions Shift.

**Blocked by:** 70, 71, as they change what is listed

**Status:** completed

- [x] "Controls" is in the File menu, also while no ROM is open
- [x] The dialog has one short table with a row per combination, grouped by camera, objects and file, and fits at 1280x800 without scrolling
- [x] Shift+drag is near the top and says that it moves the camera up, down and sideways in Fly mode
- [x] It lists: drag, Shift+drag, wheel, WASD and arrows, 0 to 7 for areas, click and Ctrl+click to select, dragging a gizmo, Up and Down to step through objects, Ctrl+O and Ctrl+S
- [x] Where a combination differs between Fly, Orbit, Isometric and the fixed views, the row says so
- [x] Every row is checked against the code, and nothing that reacts to a key is missing
- [x] It is a window like "ROM Info", so the 3D view can be used while it is open. It does not change the ROM or the selection
- [x] The tooltip of the camera modes stays and does not contradict the dialog
- [x] App test: the menu entry opens the dialog and it closes again

Decision: no new keys for flying up and down for now. If the customer still misses them after seeing the dialog, Ctrl is a poor choice, because Ctrl+S saves the ROM.
