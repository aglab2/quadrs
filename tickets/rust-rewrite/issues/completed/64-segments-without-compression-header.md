# 64: Segments without a compression header

**What to build:** Decomp ROMs whose segments are plain DEFLATE streams or not compressed at all open.

**Blocked by:** None

**Status:** completed

- [x] A DEFLATE stream without header is accepted if it ends at most 64 bytes before the end of its block
- [x] Segment 0x02 is taken as uncompressed if it has the ends of several display lists. Then other blocks of unknown format are loaded as they are, and can be edited
- [x] `rom_verify` compares segment 0x02 of the uncompressed HackerSM64 build with the unpacked one of the MIO0 build and opens all levels, instead of expecting an error
- [x] Unit test for the streams
- [x] Retail ROM: `us.json` does not change, because nothing of this applies to it. The golden tests, the fork tests and `rom_verify` are green

The Preservation Project (Hotfix) opens with all levels. RTYI Demo TWO and That_Time_I_Became_Friends list 31 levels, of which 6 and 4 fail, and lack much of their geometry because of the command lengths (see ticket 63). Ticket 68 fixes this.
