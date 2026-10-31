# 28: Main window panel composition

**What to build:** The application window has a fixed panel layout that all subsequent UI tickets plug their content into: a top bar (menu + status), a left sidebar (for level/area selector and object/warp list tabs), and a central content area (for the 3D viewport, texture editor, and script dump panels). The panels are sized and arranged to match the spatial organization of the current Quad64 C# application.

**Blocked by:** 17 — quad64-app desktop shell + service wiring

**Status:** ready-for-agent

- [ ] `TopBottomPanel::top` hosts the menu bar and a status bar strip
- [ ] `SidePanel::left` hosts a resizable sidebar (placeholder content; filled by later tickets)
- [ ] `CentralPanel` hosts the main content area (placeholder; 3D viewport slots in here via #21)
- [ ] Panel proportions are reasonable at 1280×800 and scale on resize without clipping
- [ ] No content from later tickets is required — panels render with empty/placeholder state cleanly
