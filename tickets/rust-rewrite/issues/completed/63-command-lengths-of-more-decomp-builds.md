# 63: Command lengths of more decomp builds

**What to build:** The lengths of geo and behavior commands are read from the handlers. In 26 ROMs the handlers were not found or not understood, so billboards were read as 16 bytes instead of 8.

**Blocked by:** None

**Status:** completed

- [x] Values kept on the stack are followed, as in builds without optimization
- [x] If no load leads to the handlers, they are located by the starts of functions: only at the right place do most addresses of the table begin a function
- [x] A table of behavior handlers that is not next to the geo handlers is found by its lengths
- [x] Unit test for the location
- [x] Retail ROM: `us.json` does not change, because nothing of this applies to it. The golden tests, the fork tests and `rom_verify` are green

In all 26 ROMs billboards are 8 bytes long now. In some of them the lengths of the behavior commands are still unknown.

Not covered: RTYI Demo TWO and That_Time_I_Became_Friends, which are linked with link-time optimization. Their geo handlers spread over 35 KB. Ticket 68 covers them.
