"""Display lists of a HackerSM64 tree, one text line per command that matters for a model viewer."""

GFX_MACROS = {
    "gsSPVertex": 3, "gsSP1Triangle": 4, "gsSP2Triangles": 8, "gsSPDisplayList": 1, "gsSPBranchList": 1,
    "gsSPEndDisplayList": 0, "gsDPSetTextureImage": 4, "gsSPTexture": 5, "gsSPSetGeometryMode": 1,
    "gsSPClearGeometryMode": 1, "gsSPGeometryMode": 2, "gsSPGeometryModeSetFirst": 2, "gsSPLightColor": 2,
    "gsSPLight": 2, "gsDPSetTileSize": 5, "gsDPSetTile": 12, "gsDPSetFogColor": 4,
    "gsDPLoadTextureBlock": 12, "gsDPLoadTextureBlock_4b": 11,
}
SIZ_4B, SIZ_16B, SIZ_32B = 0, 2, 3
LOAD_TILE, LIGHT_BYTES, MODE_BITS = 7, 24, 0xFFFFFF


def tile(fmt, siz, number, cmt, cms):
    return f"P {fmt << 5 | siz << 3} {number} {cmt} {cms}"


def texture_block(address, fmt, siz, width, height, cms, cmt):
    load = max(siz, SIZ_16B)
    return [f"I {fmt << 5 | load << 3} 0 {address:08X}", tile(fmt, load, LOAD_TILE, cmt, cms),
            tile(fmt, siz, 0, cmt, cms), f"S 0 0 0 {(width - 1) << 2} {(height - 1) << 2}"]


def gfx_lines(sources, name):
    source = next(s for s in sources if name in s.arrays)
    lines = []
    for command, *args in source.arrays[name]:
        if command in ("gsSPDisplayList", "gsSPBranchList"):
            target = args[0].strip()
            lines.append(f"{'D' if command == 'gsSPDisplayList' else 'B'} {source.value(target):08X}")
            lines += gfx_lines(sources, target)
            if command == "gsSPBranchList":
                break
            continue
        if command == "gsSPEndDisplayList":
            lines.append("E")
            break
        n = [source.value(a.replace("&", "", 1) if a.strip().startswith("&") else a) for a in args]
        if command == "gsSPVertex":
            lines.append(f"V {n[0]:08X} {n[1]} {n[2]}")
        elif command == "gsSP1Triangle":
            lines.append(f"T {n[0]} {n[1]} {n[2]}")
        elif command == "gsSP2Triangles":
            lines += [f"T {n[0]} {n[1]} {n[2]}", f"T {n[4]} {n[5]} {n[6]}"]
        elif command == "gsDPSetTextureImage":
            lines.append(f"I {n[0] << 5 | n[1] << 3} {n[2] - 1} {n[3]:08X}")
        elif command == "gsSPTexture":
            lines.append(f"X {n[0]} {n[1]}")
        elif command == "gsSPSetGeometryMode":
            lines.append(f"G {MODE_BITS:06X} {n[0]:06X}")
        elif command == "gsSPClearGeometryMode":
            lines.append(f"G {MODE_BITS & ~n[0]:06X} 000000")
        elif command.startswith("gsSPGeometryMode"):
            lines.append(f"G {MODE_BITS & ~n[0]:06X} {n[1]:06X}")
        elif command == "gsSPLightColor":
            lines += [f"C {(n[0] - 1) * LIGHT_BYTES + word} {n[1]:08X}" for word in (0, 4)]
        elif command == "gsSPLight":
            lines.append(f"M {n[1]} {n[0]:08X}")
        elif command == "gsDPSetTileSize":
            lines.append("S " + " ".join(map(str, n)))
        elif command == "gsDPSetTile":
            lines.append(tile(n[0], n[1], n[4], n[6], n[9]))
        elif command == "gsDPSetFogColor":
            lines.append("F " + " ".join(map(str, n)))
        elif command == "gsDPLoadTextureBlock":
            lines += texture_block(n[0], n[1], n[2], n[3], n[4], n[6], n[7])
        elif command == "gsDPLoadTextureBlock_4b":
            lines += texture_block(n[0], n[1], SIZ_4B, n[2], n[3], n[5], n[6])
    return lines
