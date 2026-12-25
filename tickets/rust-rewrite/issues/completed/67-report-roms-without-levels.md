# 67: Report ROMs without levels

**What to build:** A ROM whose startup script could not be read opened with an empty list and no message.

**Blocked by:** None

**Status:** completed

- [x] `RomSession::startup_error` says why there are no levels; the app shows it as an error and `quad64-cli inspect` prints it
- [x] If the script of the startup level is damaged, the levels are listed by way of another level
- [x] App test with a damaged retail ROM
- [x] Retail ROM: `us.json` does not change, because nothing of this applies to it. The golden tests, the fork tests and `rom_verify` are green


