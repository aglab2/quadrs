# 16: quad64-cli headless inspect/diff/patch

**What to build:** A CLI binary lets a developer open a ROM and print metadata, dump scripts, diff two ROMs, or apply a named patch — all without a GUI. This enables scripted regression runs and automation workflows.

**Blocked by:** 14 — quad64-sm64 service API seam

**Status:** ready-for-agent

- [ ] `quad64-cli inspect <rom>` prints region, format, level list
- [ ] `quad64-cli dump <rom> --level <id> --kind levelscript|geo|fast3d|behavior` prints dump
- [ ] `quad64-cli diff <rom-a> <rom-b>` reports byte differences at the object/warp level
- [ ] Exit codes are non-zero on error; errors printed to stderr
- [ ] `--help` output documents all subcommands
