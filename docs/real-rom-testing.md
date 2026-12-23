# Real-ROM testing

Unit tests on synthetic bytes only prove the code agrees with itself. `rom_verify` checks what we
extract from a **real ROM** against ground truth that does not come from the Rust code:

1. publicly known ROM facts (hash, header, CRCs), hard-coded in `checks/identity.rs`;
2. **golden files** produced by the ORIGINAL C# Quad64 code in `orig/` (the oracle).

Run: `cargo run --release -p quad64-sm64 --bin rom_verify [ROM] [--only AREA]`
(ROM defaults to `$QUAD64_ROM`, else `baserom.us.z64` in the repo root; it is gitignored, never commit ROMs.)
Exit 0 = all pass. A missing golden file is a FAIL, never a skip.

## Layout

| Piece | Path |
|---|---|
| Check registry (one line per area) | `quad64-sm64/src/bin/rom_verify/checks/mod.rs` |
| One check per area | `quad64-sm64/src/bin/rom_verify/checks/<area>.rs` |
| Shared helpers (`Ctx`, `golden`, `sha1_hex`, `be32`) | `quad64-sm64/src/bin/rom_verify/ctx.rs` |
| Golden data (committed, tab-separated, first column = key) | `quad64-sm64/golden/<area>.tsv` |
| Oracle program (C#, wraps original code) | `tools/oracle/<area>/Oracle.cs` + `sources.txt` |
| Regenerate golden | `tools/oracle/gen_golden.sh <area> <rom>` |

`mio0` is the worked example: read `tools/oracle/mio0/Oracle.cs` and `checks/mio0.rs` side by side.

## Decomp ROMs

The original C# code cannot open HackerSM64 ROMs, so the `decomp` areas use the build that produced the ROM as
the oracle: linker symbols from `sm64.elf` and the uncompressed files next to every packed segment. The ROM is
`$QUAD64_DECOMP_ROM`, else `HackerSM64/build/us_n64/sm64.z64`. Golden data belongs to one exact build (its first row
is the ROM's sha1), so regenerate it after rebuilding (needs `mips-linux-gnu-nm`):

```bash
python3 tools/oracle/decomp/oracle.py HackerSM64/build/us_n64 > quad64-sm64/golden/decomp.tsv
```

`decomp_compression` needs one ROM per HackerSM64 `COMPRESS` option, in `$QUAD64_DECOMP_VARIANTS`, else
`decomp-variants/` in the repo root (gitignored). Building them needs the N64 toolchain and takes about a minute;
regenerate the golden data afterwards, because the ROMs depend on the toolchain version:

```bash
tools/oracle/decomp/build_variants.sh HackerSM64 decomp-variants
python3 tools/oracle/decomp/compression.py decomp-variants > quad64-sm64/golden/decomp_compression.tsv
```

To support another format, implement `Compressor` (`quad64-sm64/src/compression/mod.rs`), add it to `COMPRESSORS`, and
move the variant from `UNSUPPORTED` to `SUPPORTED` in `checks/decomp_compression.rs`.

`decomp_fast3d` and `decomp_service` also compare geometry and backgrounds with the retail ROM. The app tests
`decomp` and `viewer` open the same decomp ROM and are skipped without it.

## Golden regression suite (`cargo test -p quad64-sm64 --test regression`)

ROM fixtures are supplied out-of-band and never committed. The suite looks for them in:

| Source | Meaning |
|---|---|
| `QUAD64_FIXTURES=<dir>` | every `*.z64`/`*.v64`/`*.n64` in the directory (any region, vanilla or extended) |
| `QUAD64_ROM=<file>` | a single ROM; defaults to `baserom.us.z64` in the repo root |

Every fixture goes through edit -> save -> reopen in all three byte orders. Golden byte diffs, script dump
snapshots and the fake-MIO0 / extra-level variants (derived in memory from the ROM) need the US retail ROM.
With no fixtures the ROM-dependent tests print `skipping: ...` and pass, which is what happens in CI.

The cases live in `quad64-sm64/tests/regression/cases.rs` and are shared with the `regression` area of
`rom_verify`; expected values come from `tools/oracle/regression`.

## 3D viewer (`cargo test --release -p quad64-app --test viewer`)

`golden/render.tsv` comes from the original viewer itself: `tools/oracle/render` compiles every original source
file and draws with real OpenGL. It holds camera steps, 80x60 downscaled pictures of six levels in three views,
and the object under each cell according to the original's color picking. It needs an X display:

```bash
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET xvfb-run -a -s "-screen 0 1280x800x24" \
    tools/oracle/gen_golden.sh render baserom.us.z64
```

Set `ORACLE_PNG=<dir>` to also save the original's full-size pictures. The viewer tests render offscreen and are
skipped without a GPU adapter or ROM. `WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1` runs them on the CPU renderer.
These goldens are checked by the app tests, not by `rom_verify`, because the renderer lives in `quad64-app`.

## Recipe: adding an area (do this in every ticket that extracts data from a ROM)

1. **Oracle.** Create `tools/oracle/<area>/Oracle.cs` with a `Main(string[] args)` that loads `args[0]`
   (the ROM), drives the original Quad64 class (e.g. `ROM.cs`, `LevelScripts`), and prints one TSV row per
   extracted item; first column is a stable key (e.g. hex offset, or `level:area:index`). List the `orig/`
   source files it needs in `sources.txt` (paths relative to the area dir). If an original class pulls in
   WinForms/OpenTK, copy the minimal logic into the oracle *verbatim* rather than re-deriving it.
2. **Generate.** `tools/oracle/gen_golden.sh <area> baserom.us.z64`; commit `golden/<area>.tsv`.
   Eyeball a few rows against what you know about SM64 (level IDs, object counts); the oracle is
   authoritative but a harness bug is still possible.
3. **Check.** Create `checks/<area>.rs` with `pub fn run(ctx: &mut Ctx)`: call the Rust API on `ctx.rom`,
   compare to `ctx.golden("<area>")` row by row. Compare the *full* extracted data (or a sha1 of it),
   not just counts. Register it in `checks/mod.rs`.
4. **Prove it can fail.** Corrupt a byte the check depends on (copy the ROM to the scratchpad) and confirm
   `rom_verify` reports FAIL. Don't skip this; a check that cannot fail is worthless.
5. **Ticket.** Tick the "real-ROM verification" checkbox only when 1-4 are done.

Never generate expected values from the Rust code under test. If the oracle cannot be run for some item,
use a documented known-good constant (with source) instead, and say so in the check.

## Other regions / ROM types

Same recipe: the oracle runs on any ROM, so generate goldens per ROM (`golden/<rom-id>/<area>.tsv`,
and pass the golden dir as the second positional argument). Current goldens are US only.
