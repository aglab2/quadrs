# 24: Texture editor UI

**What to build:** A user can open the texture editor, browse textures referenced in the loaded level/area, select one, view it, import a replacement image, and save the encoded bytes back into the ROM buffer. All texture formats currently supported by Quad64 are available.

**Blocked by:** 28 — main window panel composition; 18 — ROM open + level/area selection UI; 12 — Texture format encode/decode

**Status:** completed

- [x] Texture list populated from Fast3D image references in the loaded area
- [x] Selected texture displayed as a decoded RGBA preview
- [x] Import dialog accepts PNG/BMP and re-encodes to the target format
- [x] Encoded bytes written back via the service API
- [x] Format selector matches all formats in the current `TextureEditor` form
