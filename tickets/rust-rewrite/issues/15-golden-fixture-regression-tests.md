# 15: Golden fixture regression test suite

**What to build:** A CI test suite loads fixture ROMs for every supported region and ROM type, performs a parse→mutate→save→reopen round-trip, and asserts byte-level correctness. Script dump outputs are snapshot-tested. All spec-listed edge cases are covered.

**Blocked by:** 14 — quad64-sm64 service API seam

**Status:** ready-for-agent

- [ ] Real ROM fixtures provided out-of-band (not committed to repo); test runner skips fixture-dependent tests gracefully when the fixture directory is absent, and documents how to supply fixtures via an environment variable or config file
- [ ] Round-trip test: open → make known object/warp edit → save → reopen → assert field values
- [ ] Byte-diff assertion for each edit type matches a golden buffer
- [ ] Snapshot tests for LevelScript, GeoLayout, Fast3D, and behavior dump outputs
- [ ] Edge-case tests: fake-MIO0 path, segment 0x02/0x15 init quirks, unknown/extra level IDs
- [ ] All tests green in CI
