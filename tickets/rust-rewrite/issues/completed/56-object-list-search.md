# 56: Search, group and sort the object list

**What to build:** A magnifying glass button beside the object list opens a filter box, "Group by" and "Sort by". See ADR 0002.

**Blocked by:** None

**Status:** completed

- [x] Until the button is clicked, the list looks and behaves as before
- [x] The filter matches parts of object names, ignoring case, in all areas of the open level
- [x] Matches show their area; choosing one in another area switches to that area and selects it
- [x] "Group by" offers placement kind and acts. Masks `0x1F` and `0x3F`, macro and special objects are one "All acts" group, mask 0 is "Never appears", other masks are named by their acts
- [x] "Sort by" offers ROM order and name, within each group
- [x] Up and Down step through the list as filtered, grouped and sorted, skip closed groups and scroll to the selection. They only do so while the list has focus; the 3D view still flies with the arrows
- [x] Stepping in Orbit mode moves the camera to each object
- [x] Closing the controls brings back the plain list and keeps the selection
- [x] Act masks written to the ROM do not change: `all_acts` stays as `set_act_mask` sets it
- [x] Real-ROM verification: app tests search, group and step through a level of the retail ROM with several areas, compared with `objects` in `us.json`

Note: warps keep their plain list. The original Quad64 has none of this.
