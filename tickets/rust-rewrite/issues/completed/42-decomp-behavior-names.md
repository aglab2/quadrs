# 42: Behavior names in decomp ROMs

**What to build:** Behaviors of HackerSM64 forks have names in the editor instead of "Undefined Behavior", guessed from the functions they call.

**Blocked by:** 41 — Exact geo command lengths from the code of their handlers

**Status:** completed

- [x] The behavior table is found in segment 0x13 or in engine memory, with every behavior of the linker map
- [x] Names come from the behavior's symbol, from functions that only it calls, or from the HackerSM64 behavior with the same commands in the same place
- [x] Behaviors that only call shared functions show which one
- [x] Guesses are marked with a `?` and explained in a tooltip
- [x] Objects without a combo are listed by the name of their behavior
- [x] Real-ROM verification: `rom_verify` compares all HackerSM64 names with the linker symbols, and `cargo test --test forks` counts right and wrong names in all eight forks, with and without their symbols

Note: the original editor has no names for decomp ROMs. HackerSM64 itself is the source of the known behaviors, so only the other forks measure how good the guesses are. Without symbols nothing is named in Star Road, because its `randomize_object` command is then unknown.
