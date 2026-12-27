# 81: Tell Bowser fights from their courses

**What to build:** The level list tells each Bowser fight from the course before it. Today both have the same name.

**Blocked by:** None

**Status:** open

- [ ] Levels `11`, `13` and `15` end in "(Course)" and `1E`, `21` and `22` in "(Fight)", such as "Bowser in the Dark World (Fight) (0x1E)"
- [ ] The names of the ROM are kept, so a hack with other names gets the same endings
- [ ] An ending is only added when both levels of a pair are in the ROM and share a course
- [ ] The level list, warp targets, title and CLI all show it. The course name in exports does not change
- [ ] Real-ROM verification: in `levels` of `us.json` only the labels of these six levels change
