# 65: Collision formats of hacks

**What to build:** 151 of the 176 levels that failed to load did so in their collision.

**Blocked by:** None

**Status:** completed

- [x] Renumbered surface types: the size of the triangles of each type is searched, so that all groups lead to the end and all indices are vertices. This is only used if the known formats fail
- [x] Patchmaker's Workshop: a group has a header of five halfwords, then triangles of 8 bytes
- [x] Peach's Fury: types and commands have 32 bits. The lower 8 are the type, the others are not shown. It was silently skipped before
- [x] Unit tests for the three formats
- [x] Retail ROM: `us.json` does not change, because nothing of this applies to it. The golden tests, the fork tests and `rom_verify` are green

All levels of IronMario 64, SM64 Randomizer, PPSH and Patchmaker's Workshop load. Every collision map of Patchmaker's Workshop that was looked at ends exactly at its end command. Level 05 of mitm.z64 still fails.
