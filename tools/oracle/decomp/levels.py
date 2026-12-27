"""Level contents of a HackerSM64 tree, read from its C sources instead of from the ROM.

Every levels/*/script.c and leveldata.c goes through the C preprocessor with the level command,
collision and object macros redefined to print their arguments, so nothing here depends on how the
commands are encoded in the ROM.
"""

import hashlib
import re
import subprocess

from gfx import GFX_MACROS, gfx_lines
from scripts import GEO_MACROS, behavior_lines, behavior_text, geo_lines

def symbols(elf):
    out = subprocess.run(["mips-linux-gnu-nm", elf], check=True, capture_output=True, text=True)
    table = {}
    for line in out.stdout.splitlines():
        fields = line.split()
        if len(fields) == 3:
            table[fields[2]] = int(fields[0], 16) & 0xFFFFFFFF
    return table


DEFINES = [
    "VERSION_US=1", "F3DZEX_NON_GBI_2=1", "F3DEX_GBI_2=1", "F3DEX_GBI_SHARED=1", "NO_ERRNO_H=1",
    "_FINALROM=1", "NDEBUG=1", "LZ4T=1", "TARGET_N64", "_LANGUAGE_C", "N_AUDIO=1", "EEP=1", "EEP4K=1",
]
MACROS = {
    "OBJECT_WITH_ACTS": 10, "OBJECT": 9, "WARP_NODE": 5, "PAINTING_WARP_NODE": 5, "INSTANT_WARP": 5,
    "AREA": 2, "END_AREA": 0, "TERRAIN": 1, "MACRO_OBJECTS": 1, "JUMP_LINK": 1,
    "LOAD_MODEL_FROM_GEO": 2, "LOAD_MODEL_FROM_DL": 3,
    "MACRO_OBJECT": 5, "MACRO_OBJECT_WITH_BEH_PARAM": 6,
    "SPECIAL_OBJECT": 4, "SPECIAL_OBJECT_WITH_YAW": 5, "SPECIAL_OBJECT_WITH_YAW_AND_PARAM": 6,
    "COL_VERTEX": 3, "COL_TRI_INIT": 2, "COL_TRI": 3, "COL_TRI_SPECIAL": 4, "COL_WATER_BOX": 6,
}
MACROS |= GFX_MACROS
MACROS |= {name: len(spec[1]) for name, spec in GEO_MACROS.items()}
OBJECT_FIELDS = 10
ALL_ACTS = 0x3F
MOVING_SURFACE_TABLES = {
    "geo_movtex_draw_nocolor": "gMovtexNonColored",
    "geo_movtex_draw_colored": "gMovtexColored",
    "geo_movtex_draw_colored_no_update": "gMovtexColored",
    "geo_movtex_draw_colored_2_no_update": "gMovtexColored2",
}


def printing_macros(macros):
    lines = []
    for name, count in macros.items():
        args = [f"a{i}" for i in range(count)]
        lines += [f"#undef {name}", f"#define {name}({','.join(args)}) @{name};{';'.join(args)}@"]
    return lines


def wrapper(sources):
    lines = [
        '#include <ultra64.h>', '#include "sm64.h"', '#include "level_commands.h"',
        '#include "level_misc_macros.h"', '#include "surface_terrains.h"', '#include "model_ids.h"',
        '#include "macro_preset_names.h"', '#include "special_preset_names.h"',
        '#include "special_presets.h"', '#include "macro_presets.h"', '#include "geo_commands.h"',
    ]
    lines += printing_macros(MACROS)
    return "\n".join(lines + [f'#include "{s}"' for s in sources]) + "\n"


def preprocess(tree, build, sources, text=None):
    includes = ["include/n64", "include", build, build / "include", "src", ".", "include/hvqm", "include/libc"]
    command = ["gcc", "-E", "-P", "-nostdinc", "-x", "c", "-Wno-trigraphs", "-w"]
    command += [f"-I{i}" for i in includes] + [f"-D{d}" for d in DEFINES] + ["-"]
    out = subprocess.run(command, input=text or wrapper(sources), cwd=tree, check=True, capture_output=True, text=True)
    return out.stdout


class Source:
    def __init__(self, text, symbols):
        self.text = text
        self.names = dict(symbols)
        for body in re.findall(r"\benum\b[^{;]*\{([^}]*)\}", text):
            value = -1
            for item in filter(None, (i.strip() for i in body.split(","))):
                name, _, expression = item.partition("=")
                value = self.value(expression) if expression.strip() else value + 1
                self.names[name.strip()] = value
        self.arrays = {
            name: [m.group(1).split(";") for m in re.finditer(r"@([^@]*)@", body)]
            for name, body in re.findall(r"\b(\w+)\s*\[\]\s*=\s*\{(.*?)\};", text, re.S)
        }
        self.special = self.table(text, "SpecialObjectPresets")
        self.macro = self.table(text, "MacroObjectPresets")

    def table(self, text, name):
        found = re.search(name + r"\s*\[\]\s*=\s*\{(.*?)\};", text, re.S)
        body = found.group(1) if found else ""
        return [[self.value(v) for v in row.split(",")] for row in re.findall(r"\{([^}]*)\}", body)]

    def value(self, expression):
        expression = re.sub(r"\((?:s8|u8|s16|u16|s32|u32|void\s*\*|Texture\s*\*)\)", "", expression)
        expression = re.sub(r"\b(0[xX][0-9a-fA-F]+|\d+)[uUlL]+\b", r"\1", expression)
        expression = re.sub(r"\b0+(\d+)\b", r"\1", expression)
        return int(eval(expression.strip(), {}, self.names))


def digest(rows):
    text = "".join(row + "\n" for row in rows)
    return [str(len(rows)), hashlib.sha1(text.encode()).hexdigest()]


def u(value, bits):
    return f"{value & ((1 << bits) - 1):0{bits // 4}X}"


class Walk:
    def __init__(self, source):
        self.s = source
        self.areas = {}
        self.area = None
        self.models = {}
        self.geo = {}

    def run(self, name):
        for command, *args in self.s.arrays[name]:
            self.step(command, args)

    def step(self, command, args):
        v = self.s.value
        if command == "JUMP_LINK":
            return self.run(args[0].strip())
        if command == "AREA":
            self.area = self.areas.setdefault(
                v(args[0]), {k: [] for k in ("obj", "macro", "special", "warp", "tri", "vtx", "water")})
            self.area["geo"] = v(args[1])
            self.geo[f"A{v(args[0]):02X}"] = args[1].strip()
        elif command == "END_AREA":
            self.area = None
        elif command.startswith("LOAD_MODEL"):
            self.models[v(args[0])] = v(args[1])
            self.geo[f"M{v(args[0]):04X}"] = args[1].strip()
        elif command.startswith("OBJECT"):
            n = [v(a) for a in args] + [ALL_ACTS] * (OBJECT_FIELDS - len(args))
            fields = [u(n[-1], 8), u(n[0], 16)] + [u(i, 16) for i in n[1:7]] + [u(n[7], 32), u(n[8], 32)]
            self.area["obj"].append(" ".join(fields))
        elif command in ("WARP_NODE", "PAINTING_WARP_NODE", "INSTANT_WARP"):
            n = [v(a) for a in args]
            kind = command[0]
            n = n if kind == "I" else n[:4]
            self.area["warp"].append(f"{kind} " + " ".join(str(i) for i in n))
        elif command == "MACRO_OBJECTS":
            for _, *m in self.s.arrays[args[0].strip()]:
                self.macro([v(a) for a in m])
        elif command == "TERRAIN":
            self.terrain(self.s.arrays[args[0].strip()])

    def macro(self, n):
        behavior, model, _ = self.s.macro[n[0]]
        self.area["macro"].append(" ".join(
            [str(n[0] + 0x1F), u(model, 16), u(behavior, 32)] + [u(i, 16) for i in n[2:5]]))

    def terrain(self, rows):
        kind = None
        for command, *args in rows:
            n = [self.s.value(a) for a in args]
            if command == "COL_VERTEX":
                self.area["vtx"].append(" ".join(u(i, 16) for i in n))
            elif command == "COL_WATER_BOX":
                self.area["water"].append(n)
            elif command == "COL_TRI_INIT":
                kind = n[0]
            elif command.startswith("COL_TRI"):
                self.area["tri"].append(" ".join(str(i) for i in [kind] + n[:3]))
            elif command.startswith("SPECIAL_OBJECT"):
                model, behavior = next((r[3], r[4]) for r in self.s.special if r[0] == n[0])
                if behavior:
                    self.area["special"].append(" ".join(
                        [str(n[0]), u(model, 16), u(behavior, 32)] + [u(i, 16) for i in n[1:4]]))


def moving_surfaces(tree, build):
    text = preprocess(tree, build, [], '#include "src/game/moving_texture.c"\n')
    source = Source(text, {})
    tables = {}
    for table, body in re.findall(r"struct MovtexObject (\w+)\[\] = \{(.*?)\n\};", text, re.S):
        tables[table] = {}
        for row in re.findall(r"\{([^{}]*)\}", body):
            surface, texture, count, *lists, red, green, blue, alpha, layer = [f.strip() for f in row.split(",")]
            if surface := source.value(surface):
                color = "".join(u(source.value(c), 8) for c in (red, green, blue, alpha))
                tables[table][surface] = (source.value(texture), source.value(count), lists, color, source.value(layer))
    textures = re.search(r"gMovtexIdToTexture\[\] = \{(.*?)\};", text, re.S).group(1)
    names = [name.strip() for name in textures.split(",") if name.strip()]
    cases = re.findall(r"case\s+([^:]+):\s*return (\w+_movtex_\w+);", text)
    return tables, names, {source.value(number): name for number, name in cases}


def numbers(source, name):
    body = re.search(r"\b" + name + r"\s*\[\]\s*=\s*\{(.*?)\};", source.text, re.S).group(1)
    return [source.value(v) for v in body.split(",") if v.strip()]


def water_surfaces(source, surfaces, number, boxes):
    _, textures, collections = surfaces
    collection = re.search(
        r"\b" + collections[number] + r"\s*\[\]\s*=\s*\{(.*?)\};", source.text, re.S).group(1)
    lists = {source.value(i): name for i, name in re.findall(r"\{([^,{}]+),\s*(\w+)\s*\}", collection)}
    for box, *_, height in boxes:
        if box not in lists:
            continue
        count, *fields = numbers(source, lists[box])
        for quad in (fields[i * 14:i * 14 + 14] for i in range(count)):
            _, _, scale, *corners, direction, opacity, texture = quad
            repeat = 32 * (32 * scale - 1)
            first_turn = repeat if direction == 1 else -repeat
            address = source.value(textures[texture])
            yield [box, height, " ".join(map(str, corners)), u(address, 32), opacity, repeat, first_turn]


def moving_surface(source, surfaces, args):
    tables, textures, _ = surfaces
    table = MOVING_SURFACE_TABLES.get(args[1].strip())
    if not table:
        return None
    texture, count, lists, color, layer = tables[table][source.value(args[0])]
    return lists, [textures[texture], count, color, layer]


def surface_calls(source, name, functions=MOVING_SURFACE_TABLES):
    for command, *args in source.arrays[name]:
        letters = GEO_MACROS[command][1]
        if "a" in letters:
            yield from surface_calls(source, args[letters.index("a")].strip(), functions)
        if command == "GEO_ASM" and args[1].strip() in functions:
            yield args


def display_list_names(source, name):
    for command, *args in source.arrays[name]:
        letters = GEO_MACROS[command][1]
        if "a" in letters:
            yield from display_list_names(source, args[letters.index("a")].strip())
        if "d" in letters:
            yield args[letters.index("d")].strip()


def level_rows(tree, build, linked):
    table = (tree / "levels/level_defines.h").read_text()
    levels = re.findall(r'^DEFINE_LEVEL\(\s*"[^"]*",\s*(\w+),\s*\w+,\s*(\w+)', table, re.M)
    geo = sorted(str(p.relative_to(tree)) for p in tree.glob("actors/*_geo.c"))
    models = [p for p in tree.glob("actors/*.c") if not p.name.endswith("_geo.c")]
    geo += [f"actors/{name}" for p in models for name in re.findall(r'#include "(\S+/geo\.inc\.c)"', p.read_text())]
    shared = dict(linked)
    for elf in [*build.glob("actors/*.elf"), build / "bin/segment2.elf"]:
        shared |= {k: v for k, v in symbols(elf).items() if k not in linked}
    actors = Source(preprocess(tree, build, [str(p.relative_to(tree)) for p in models] + ["bin/segment2.c"]), shared)
    seen = set()
    surfaces = moving_surfaces(tree, build)
    for level, folder in levels:
        sources = ["levels/scripts.c", f"levels/{folder}/script.c"]
        if (tree / f"levels/{folder}/leveldata.c").exists():
            sources.append(f"levels/{folder}/leveldata.c")
        if (tree / f"levels/{folder}/geo.c").exists():
            sources.append(f"levels/{folder}/geo.c")
        own = build / f"levels/{folder}/leveldata.elf"
        names = shared | (symbols(own) if own.exists() else {})
        source = Source(preprocess(tree, build, sources + geo), names)
        walk = Walk(source)
        walk.run("level_main_scripts_entry")
        walk.run(next(n for n in source.arrays if re.fullmatch(r"level_\w+_entry", n) and n != "level_main_scripts_entry"))
        key = f"{source.names[level]:02X}"
        yield [f"level:{key}", folder, ",".join(f"{a:02X}" for a in sorted(walk.areas)),
               *digest([f"{m:04X} {walk.models[m]:08X}" for m in sorted(walk.models)])]
        for model, name in walk.geo.items():
            if name in source.arrays:
                yield [f"geo:{key}:{model}", name, *digest(geo_lines(source, name))]
        lists = set()
        for name in walk.geo.values():
            lists |= set(display_list_names(source, name)) if name in source.arrays else {name}
        for model, name in walk.geo.items():
            for args in surface_calls(source, name) if name in source.arrays else ():
                (vertices, start, end, triangles), (texture, *fields) = moving_surface(source, surfaces, args)
                lists |= {start, end, triangles}
                addresses = [u(source.value(n), 32) for n in (vertices, texture)]
                yield [f"movtex:{key}:{model}:{u(source.value(args[0]), 16)}", vertices, *addresses, *fields]
        for name in sorted(lists):
            address = source.value(name)
            if not address:
                continue
            count, sha1 = digest(gfx_lines([source, actors], name))
            row_key = f"f3d:{address:08X}:{sha1[:16]}"
            if row_key not in seen:
                seen.add(row_key)
                yield [row_key, name, count]
        for area, data in sorted(walk.areas.items()):
            calls = surface_calls(source, walk.geo[f"A{area:02X}"], ["geo_movtex_draw_water_regions"])
            for number in dict.fromkeys(source.value(args[0]) for args in calls):
                for i, fields in enumerate(water_surfaces(source, surfaces, number, data["water"])):
                    yield [f"water:{key}:{area:02X}:{number:04X}:{i}", *fields]
            row = [f"area:{key}:{area:02X}", u(data["geo"], 32)]
            for part in ("obj", "macro", "special", "warp", "vtx", "tri"):
                values = sorted(data[part]) if part == "warp" else data[part]
                row += digest(values)
            yield row


def behavior_rows(tree, build, symbols):
    source = Source(preprocess(tree, build, [], behavior_text(tree, printing_macros)), symbols)
    for name in source.arrays:
        if name.startswith("bhv"):
            yield [f"bhv:{symbols[name]:08X}", name, *digest(list(behavior_lines(source, name)))]
