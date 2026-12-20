# 16: quad64-cli headless inspect/diff/patch

**What to build:** A CLI binary lets a developer open a ROM and print metadata, dump scripts, diff two ROMs, or apply a named patch — all without a GUI. This enables scripted regression runs and automation workflows.

**Blocked by:** 14 — quad64-sm64 service API seam

**Status:** completed

- [x] `quad64-cli inspect <rom>` prints region, format, level list
- [x] `quad64-cli dump <rom> --level <id> --kind levelscript|geo|fast3d|behavior` prints dump
- [x] `quad64-cli diff <rom-a> <rom-b>` reports byte differences at the object/warp level
- [x] Exit codes are non-zero on error; errors printed to stderr
- [x] `--help` output documents all subcommands
- [x] Real-ROM verification: `quad64-cli/tests/real_rom.rs` drives every subcommand on `baserom.us.z64` (`QUAD64_ROM`) and compares against the ORIGINAL C# oracle goldens (`levelscript`, `geolayout`, `fast3d`, `behavior`, `objects`, `warps`, `mutation`); ROMs rebuilt from golden bytes must hash to the `mutated:O/W/P` goldens before `diff`/`patch` are checked. Verified to fail on a corrupted ROM copy.
