# 71: Step through objects while moving the camera

**What to build:** In Orbit mode, Up and Down step through the objects while the camera is being turned. Today a press in the 3D view takes the focus from the object list, and the arrows then do nothing in Orbit mode. They also only step while the search controls are open.

**Blocked by:** None

**Status:** completed

- [x] In every camera mode but Fly, Up and Down step through the objects also when the 3D view has the focus or the pointer is over it, but never while a text field is edited
- [x] It works while the mouse button is held: the drag goes on around the new object and keeps its angle and distance
- [x] Stepping during a gizmo drag does nothing, so no other object is moved by it
- [x] It works with the search controls closed, in the order of the plain list. With them open, the filter, grouping and sorting apply
- [x] The list scrolls to the selection
- [x] In Fly mode the arrows still fly when the 3D view has the focus, and step when the list has it
- [x] ADR 0002 says that the arrows only step while the list has focus; it is updated
- [x] App tests on the retail ROM: drag in Orbit mode, press Down during and after the drag, and compare the selection and the camera angle
