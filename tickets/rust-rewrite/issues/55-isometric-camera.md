# 55: Isometric camera

**What to build:** An "Isometric" camera mode beside the existing ones, with an orthographic projection.

**Blocked by:** None

**Status:** open

- [ ] "Isometric" is one more entry in the camera modes, with no other new controls
- [ ] Dragging slides the view and the wheel zooms it
- [ ] Clicking selects the object under the pointer: rays are parallel in this mode, while `Ray::through` starts all of them at the camera
- [ ] The move and rotate gizmos keep their size on the screen at every zoom and follow the pointer; `world_per_pixel` divides by the depth today
- [ ] Depth offsets are correct: `depth_offset` comes from the perspective matrix and `strip_vertex` divides it by the depth
- [ ] Nothing in the level is cut off by the near plane when zoomed in
- [ ] The other camera modes, also Top and Front, keep their perspective projection
- [ ] Tests: a point projected and picked again gives the same ray, and a level of the retail ROM is rendered and an object in it picked

Note: the original Quad64 has no such mode.
