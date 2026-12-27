# 85: Text of dialogs

**What to build:** Signs, Toads and Bob-omb Buddies show the start of their dialog below its number.

**Blocked by:** None

**Status:** open

Ticket 84 shows "Dialog 32". The text is in segment 0x19 of retail, with a table of pointers and the character set of the game. No code reads it yet.

- [ ] Dialogs of retail are read, with lines and special characters
- [ ] Decomp ROMs and hacks work, or show only the number
- [ ] The properties show the first line, and the whole text as a tooltip
- [ ] Real-ROM verification: `us.json` has the dialogs with their hash and first line

Not part of this: editing dialogs.
