# 55: Isometric camera

**What to build:** An "Isometric" camera mode beside the existing ones, with an orthographic projection.

**Blocked by:** None

**Status:** completed

- [x] "Isometric" is one more entry in the camera modes, with no other new controls
- [x] Dragging slides the view and the wheel zooms it
- [x] Clicking selects the object under the pointer: rays are parallel in this mode, while `Ray::through` starts all of them at the camera
- [x] The move and rotate gizmos keep their size on the screen at every zoom and follow the pointer; `world_per_pixel` divides by the depth today
- [x] Depth offsets are correct: `depth_offset` comes from the perspective matrix and `strip_vertex` divides it by the depth
- [x] Nothing in the level is cut off by the near plane when zoomed in
- [x] The other camera modes, also Top and Front, keep their perspective projection
- [x] Tests: a point projected and picked again gives the same ray, and a level of the retail ROM is rendered and an object in it picked

Note: the original Quad64 has no such mode.

## Result

- The view looks along (-1, -1, -1), starts at the center of the level and remembers its place and zoom, like Top and Front do. Dragging moves the level exactly with the pointer at 100% camera speed.
- Near and far reach 60000 units to both sides of the center, more than any corner of the level is away from it, so the near and far settings do not apply to this mode.
- The camera in the shader is a position in perspective and a direction in this mode, so one formula covers the depth offset of walls and floor effects in both.
- Test on Bob-omb Battlefield: the floor found under the pointer has the color drawn there for 97% to 99.97% of the sampled pixels, depending on the zoom.
