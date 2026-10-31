# 27: Beta hardening: error polish, edge-case compatibility, release packaging

**What to build:** All typed errors from the service layer are surfaced to the user as readable dialog messages. All edge-case compatibility tests from ticket 15 pass. A release binary is produced by CI for the target platform(s).

**Blocked by:** 20 — Save/save-as UI; 23 — Object selection + transform; 24 — Texture editor UI; 25 — Script dump viewer UI; 26 — Settings/theme persistence

**Status:** ready-for-agent

- [ ] Every `Error` variant from `quad64-sm64` has a user-facing message string
- [ ] All error paths in the UI show a dialog rather than panicking or silently failing
- [ ] All golden fixture and edge-case tests from ticket 15 green in CI
- [ ] CI produces a release binary (and optional zip) for the target platform
- [ ] `README.md` updated with build and release instructions
