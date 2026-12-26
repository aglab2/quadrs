# Quad64 Rust Rewrite

A Rust rewrite of Quad64, the Super Mario 64 level editor. It opens Z64, V64 and N64 ROMs, shows levels in 3D,
and edits objects, warps, textures and backgrounds. You need to supply your own ROM.

## Workspace

| Crate | Purpose |
|---|---|
| `quad64-app` | The desktop editor |
| `quad64-cli` | Inspect, dump, list, diff and patch ROMs from the command line |
| `quad64-sm64` | ROM, level, texture and script handling (`RomSession`) |
| `quad64-core` | Byte buffers and common errors |

## Run

```bash
cargo run --release -p quad64-app -- [ROM]
cargo run --release -p quad64-cli -- --help
```

The editor needs a GPU with Vulkan, DirectX 12, Metal or OpenGL drivers. On Linux the file dialogs use the
XDG desktop portal. Settings and renamed object combos are kept in the `quad64` folder of the user's
configuration directory.

Data that is MIO0-compressed in the ROM (macro objects, special objects and most textures of the
retail game) can be viewed but not edited. Use an extended ROM for that.

### 3D view

| Input | Action |
|---|---|
| Left drag | Look around, or move and rotate with the gizmo |
| Shift + left drag | Pan |
| Mouse wheel | Move forward and back |
| W A S D, arrow keys | Fly |
| Click | Select an object (Ctrl adds to the selection) |
| 0 - 7 | Switch area |
| Ctrl+O, Ctrl+S | Open and save the ROM |

"Invisible walls" below the view marks where Mario is stopped by something that cannot be seen: ceilings exposed
above the edge of a floor, places without a floor, and edges where a wall lets Mario in. The search is a port of the
one in Hack64-CV and follows the collision code found in the ROM.

## Build and test

Rust 1.95 or newer is required.

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

Tests that need a ROM look for `ROMs/baserom.us.z64`, or for `QUAD64_ROM` and `QUAD64_FIXTURES`. Without one
they print `skipping` and pass, which is also what happens in CI. Before a release, run them with the ROMs
in place:

```bash
cargo run --release -p quad64-sm64 --bin rom_verify
cargo test --release --workspace
```

See `docs/real-rom-testing.md` for how those checks work.

## Release

The `Release` workflow tests, builds and zips the editor for Linux and Windows. Every push to the main
branch leaves the zips as workflow artifacts. Pushing a version tag also creates a GitHub release with them:

```bash
git tag v0.1.0
git push origin v0.1.0
```

To build the same binaries locally:

```bash
cargo build --locked --profile dist -p quad64-app
```

They are written to `target/dist`. The `dist` profile strips symbols and uses fat LTO, so it builds slowly.
For everyday work and profiling use `--release`, which keeps the symbols.
