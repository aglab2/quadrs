# Quad64 Rust Rewrite

A Rust rewrite of Quad64, the Super Mario 64 level editor. Allows to edit objects, view level, change textures.

The goal was to try out using modern AI techniques to support features original Quad was missing.

* Decomp ROMs
* Object list with search, sorting, grouping by category and graying out by act
* Invisible wall viewer
* Collision viewer that shows floor types with steepness
* Coin counter per area and act
* JSON export of objects, warps and more, for comparing hacks
* Isometric camera
* More accurate rendering: N64 combiners/rendermodes + billboards, object scale and poses
* Linux support
* Easier "vibecoding" support to add new features

## Run

1. Download the zip for Linux or Windows from [Releases](https://github.com/aglab2/quadrs/releases) and unpack it.
2. Start `quad64-app` (`quad64-app.exe` on Windows) and open your own ROM. The ROM path can also be given as an argument.

A GPU with Vulkan, DirectX 12 or OpenGL drivers is needed. On Linux the file dialogs use the XDG desktop portal.

MIO0-compressed data (macro objects, special objects and most textures of the retail game) can be viewed but not
edited. Use an extended ROM for that.

## Build

Rust 1.95 or newer is required.

```bash
cargo run --release -p quad64-app -- [ROM]
cargo run --release -p quad64-cli -- --help
cargo test --release --workspace
```
