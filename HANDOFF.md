# Handoff: display list rendering

State on 2026-12-25, after tickets 46 (color combiners), 47 (translucent surfaces), 48 (TMEM), 49 (layer order), 50 (legacy combiners), 51 (areas without collision), 52 (masks), 53 (opaque layers) and 54 (half texel). All are committed and in `tickets/rust-rewrite/issues/completed/`. No ticket is in progress.

At the commit of ticket 54 all workspace tests passed, `rom_verify` gave 72 passed and 0 failed, and clippy had no warnings. The app itself was not opened.

## Decided with the user on 2026-12-25

- **Textures that do not fit in TMEM** follow the console: TMEM is a circular buffer. No warning and no setting.
- **Display lists that make no sense on a console** are drawn as their author saw them, but only for ROMs with the Fast3D microcode of the retail game (`CombinerState::is_legacy`). The model is `LegacySm64ToolsHacks` in the user's GLideN64 fork, `~/Documents/git/luna/GLideN64`. Three of its fixes are ported. The third is for 16x2 tiles, whose masks are shrunk (`ma-opt.z64`). The user wants it only for F3D, not for the F3DEX family. Not needed so far: the fog render mode `C8113078`, which never appears in 1-cycle mode within a list, and 2-cycle combiners with equal halves, which no ROM has.
- **Masks decide the period of a texture** (ticket 52), so texels that were not loaded show leftovers. Open: `ma-opt.z64` also has 12 textures of 8x8 with masks of 8x128, mostly solid colors, that show leftovers on 1591 triangles. The rule does not cover them, and the user was told.

Counted on 2026-12-25 in retail and the 11 other ROMs, for all textures drawn with rows that do not fit in TMEM:

| ROM | Texture | Whole image in the ROM |
|---|---|---|
| PJ74 level `12` area 4 | `0707F298`, 64x64 RGBA16, 80 triangles | real artwork, the lower half is lost on a console |
| EFTJDE level `15` area 1 | `0700A328`, 128x64 RGBA16, 27 triangles | garbage after row 16, the console's result looks right |
| MA2 level `16` area 1 | `0705B928`, `07059908`, `07064790`, 64x128 RGBA16 | garbage after row 32, the console's result looks right |

## Look at this first: things that look different since ticket 48

These follow from the emulation, but nobody has compared them with the game on a console or an accurate emulator. If a user reports a broken texture, start here.

**Textures too big for TMEM repeat.** See the table above. The other suspects of ticket 48 are harmless: the 64x64 image `0706FB38` in mm is never drawn from its oversized load, and the 128x128 tiles `04009A98` and `04024D40` in MA2 only use the 64 rows that fit.

**Surfaces that lost a leftover texture:**

- mm level `04` area 3: a large wall was grey and is now black. Its combiner (`FFFFFFFFFFFDFE`) has a constant zero color.
- mgs level `04` area 1: a patch near the bridge was gold and is now white with stripes. It is shade-only, in layer 3, and its list loads no texture. The stripes are probably z-fighting, not confirmed.

**Better than before:** the TOPAZ sign in mgs level `04` area 1 was scrambled and is now readable.

Before and after pictures were compared for 11 views in 7 ROMs only. LDD, GreenStars, SM74, StarRoadN64 and HackerSM64 were not looked at for ticket 48.

## Where things are

| File | What it does |
|---|---|
| `quad64-sm64/src/tmem.rs` | 4 KB TMEM, tiles, loads, decoding. Each 64-bit word keeps its source address |
| `quad64-sm64/src/combiner.rs` | Combiner decoding, `CombinerState::material()` |
| `quad64-sm64/src/render_mode.rs` | Opaque, cutout or translucent, and the layer table read from the ROM |
| `quad64-sm64/src/fast3d.rs` | `ModelBuilder`; `TempMaterial::key` decides which mesh a triangle joins |
| `quad64-app/src/viewer/scene.rs`, `gpu.rs`, `shader.wgsl` | Second texture coordinates, combiner in the shader, translucent pipelines |

## How it behaves

- Translucency comes from the render mode, or from the layer's default when the list sets none. Geometry mode only decides culling.
- `material()` returns `None` for opaque and cutout 1-cycle surfaces that are only texture and shade. These use the `PLAIN` path of the shader, which matches the original viewer.
- The whole material is reset for every model. In the game it carries over.
- Display lists run layer by layer, but `display_lists` keeps the order of the layout. All branches of a switch are run, so one can still leak into the next within a layer.
- `ModelTexture::is_partial` means the texture is not stored in one piece in the ROM, so the editor cannot replace it.
- `viewer` removes materials before it compares pictures with the original, which ignores combiners and translucency. It also takes back the half texel, which the original lacks.
- Filtered textures are moved by half a texel in `scene.rs`, not in `Mesh::tex_coords`, which stay as in the ROM. Point sampled ones are not moved.

## Known gaps

Wrong compared with the console:

- `PLAIN` drops pixels with alpha below 0.5 even when the render mode is opaque. The original does the same. Offered to the user, not answered.
- `PLAIN` always multiplies texture by shade, also for combiners that only read the texture (decals).
- A render mode set by one display list does not carry over to the next one in its layer. Tried in ticket 49 and left out: it only changed a few object models, where branches of a switch would affect each other.
- The Z-buffered half of the layer table is always used, also where a geo layout turns the Z-buffer off.
- `G_TEXTURE_GEN` (environment mapping) coordinates are not computed.

Not emulated:

- Textures scrolled or set by the game at run time. Some EFTJDE models (levels `09` and `0C`, models `35` to `38`) name no image and are drawn white.
- Level of detail, fog, noise, and opacity that changes at run time, such as that of Boos.
- Sorting of translucent surfaces within a layer. The game does not sort them either.

Texture editor:

- Textures are listed once per address, so one image used with two palettes or formats shows only the first.
- CI textures cannot be imported.

## Practical notes

- `orig` is not in this checkout, so tickets 46 to 54 were not cross-referenced with its source, only with its recorded pictures.
- ROMs of hacks are in `_testing/`. Tests that need a missing one skip it.
- After `QUAD64_BLESS=1`, mesh ids in `us.json` shift when meshes are added. Match meshes by texture and size, not by id, to review the diff.
- Do not build a second worktree of this repo into the same `target`: cargo then links the library of the other one. Touch the sources if it happened.
