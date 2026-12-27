# 81: Tell Bowser fights from their courses

**What to build:** The level list tells each Bowser fight from the course before it. Today both have the same name.

**Blocked by:** None

**Status:** completed

- [x] Levels `11`, `13` and `15` end in "(Course)" and `1E`, `21` and `22` in "(Fight)", such as "Bowser in the Dark World (Fight) (0x1E)"
- [x] The names of the ROM are kept, so a hack with other names gets the same endings
- [x] An ending is only added when both levels of a pair are in the ROM and share a course
- [x] The level list, warp targets, title, CLI and exported labels all show it
- [x] Real-ROM verification: in `us.json` only the labels of these six levels and the names of the 18 warps that lead to them change
