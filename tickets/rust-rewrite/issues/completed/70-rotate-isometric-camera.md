# 70: Rotate the isometric camera

**What to build:** The Isometric view is controlled like the Fly camera, so its angle can be changed. Today it always looks along (-1, -1, -1), and both dragging and Shift+dragging slide it.

**Blocked by:** None

**Status:** completed

- [x] Dragging turns the view around its center, Shift+dragging slides it and the wheel zooms, as the tooltip of the camera modes already says
- [x] Dragging turns by the same angle per pixel, in the same directions and with the same pitch limits as in Fly mode. It turns around the center of the view, because turning around the distant camera would throw the level off the screen
- [x] WASD slides the view, as moving forward changes nothing in a parallel projection. Up and Down step through the objects (ticket 71)
- [x] The pitch stops before straight up and straight down, so the view never flips
- [x] The view starts at today's angle and remembers angle, center and zoom when another mode is chosen and Isometric again
- [x] Sliding still moves the level exactly with the pointer at 100% camera speed, at every angle
- [x] Clicking, gizmos and the depth offsets of walls and floor effects work at other angles; the tests of ticket 55 run at several
- [x] Nothing in the level is cut off at any angle

Note: this changes what a plain drag does since ticket 55. The original Quad64 has no such mode.
