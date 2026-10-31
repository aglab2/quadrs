# 23: Object selection + transform in 3D view

**What to build:** A user can click an object in the 3D viewport to select it. The selected object is highlighted and a 3D gizmo appears. Dragging the gizmo moves or rotates the object; the change is reflected in the property panel and in memory.

**Blocked by:** 22 — 3D level geometry display; 19 — Object + warp editing UI

**Status:** ready-for-agent

- [ ] Ray-cast picking selects the nearest object under the cursor
- [ ] Selected object rendered with highlight (outline or color tint)
- [ ] Move gizmo (3-axis handles) updates object position
- [ ] Rotate gizmo updates object rotation
- [ ] Property panel reflects gizmo-driven changes in real time
- [ ] Matches the transform workflow of the current Quad64 viewer
