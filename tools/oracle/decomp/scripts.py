"""Geo layouts and behavior scripts of a HackerSM64 tree, one text line per command.

Argument letters: l layer, t translation, r rotation, y rotation around Y, d display list,
f function, s scale, b branch type, a branch target, - not compared.
"""

import re

GEO_MACROS = {
    "GEO_BRANCH_AND_LINK": (0x00, "a"), "GEO_END": (0x01, ""), "GEO_BRANCH": (0x02, "ba"),
    "GEO_RETURN": (0x03, ""), "GEO_OPEN_NODE": (0x04, ""), "GEO_CLOSE_NODE": (0x05, ""),
    "GEO_NODE_SCREEN_AREA": (0x08, "-----"), "GEO_NODE_ORTHO": (0x09, "-"),
    "GEO_CAMERA_FRUSTUM": (0x0A, "---"), "GEO_CAMERA_FRUSTUM_WITH_FUNC": (0x0A, "---f"),
    "GEO_NODE_START": (0x0B, ""), "GEO_ZBUFFER": (0x0C, "-"), "GEO_RENDER_RANGE": (0x0D, "--"),
    "GEO_SWITCH_CASE": (0x0E, "-f"), "GEO_CAMERA": (0x0F, "--------"),
    "GEO_TRANSLATE_ROTATE": (0x10, "ltttrrr"), "GEO_TRANSLATE_ROTATE_WITH_DL": (0x10, "ltttrrrd"),
    "GEO_TRANSLATE": (0x10, "lttt"), "GEO_TRANSLATE_WITH_DL": (0x10, "ltttd"),
    "GEO_ROTATE": (0x10, "lrrr"), "GEO_ROTATE_WITH_DL": (0x10, "lrrrd"),
    "GEO_ROTATE_Y": (0x10, "ly"), "GEO_ROTATE_Y_WITH_DL": (0x10, "lyd"),
    "GEO_TRANSLATE_NODE": (0x11, "lttt"), "GEO_TRANSLATE_NODE_WITH_DL": (0x11, "ltttd"),
    "GEO_ROTATION_NODE": (0x12, "lrrr"), "GEO_ROTATION_NODE_WITH_DL": (0x12, "lrrrd"),
    "GEO_ANIMATED_PART": (0x13, "ltttd"), "GEO_BILLBOARD": (0x14, ""),
    "GEO_BILLBOARD_WITH_PARAMS": (0x14, "lttt"), "GEO_BILLBOARD_WITH_PARAMS_AND_DL": (0x14, "ltttd"),
    "GEO_DISPLAY_LIST": (0x15, "ld"), "GEO_SHADOW": (0x16, "---"), "GEO_RENDER_OBJ": (0x17, ""),
    "GEO_ASM": (0x18, "-f"), "GEO_BACKGROUND": (0x19, "-f"), "GEO_BACKGROUND_COLOR": (0x19, "-"),
    "GEO_HELD_OBJECT": (0x1C, "-----"), "GEO_SCALE": (0x1D, "ls"), "GEO_SCALE_WITH_DL": (0x1D, "lsd"),
    "GEO_CULLING_RADIUS": (0x20, "-"),
}

# opcode and the width in bits of every argument (0: not compared)
BEHAVIOR_MACROS = {
    "BEGIN": (0x00, [8]), "DELAY": (0x01, [16]), "CALL": (0x02, [32]), "RETURN": (0x03, []),
    "GOTO": (0x04, [32]), "BEGIN_REPEAT": (0x05, [16]), "END_REPEAT": (0x06, []),
    "END_REPEAT_CONTINUE": (0x07, []), "BEGIN_LOOP": (0x08, []), "END_LOOP": (0x09, []),
    "BREAK": (0x0A, []), "BREAK_UNUSED": (0x0B, []), "CALL_NATIVE": (0x0C, [32]),
    "ADD_FLOAT": (0x0D, [8, 16]), "SET_FLOAT": (0x0E, [8, 16]), "ADD_INT": (0x0F, [8, 16]),
    "SET_INT": (0x10, [8, 16]), "OR_INT": (0x11, [8, 16]), "OR_LONG": (0x12, [8, 32]),
    "BIT_CLEAR": (0x13, [8, 16]), "SET_INT_RAND_RSHIFT": (0x14, [8, 16, 16]),
    "SET_RANDOM_FLOAT": (0x15, [8, 16, 16]), "SET_RANDOM_INT": (0x16, [8, 16, 16]),
    "ADD_RANDOM_FLOAT": (0x17, [8, 16, 16]), "ADD_INT_RAND_RSHIFT": (0x18, [8, 16, 16]),
    "CMD_NOP_1": (0x19, [0]), "CMD_NOP_2": (0x1A, [0]), "SET_MODEL": (0x1B, [16]),
    "SPAWN_CHILD": (0x1C, [32, 32]), "DEACTIVATE": (0x1D, []), "DROP_TO_FLOOR": (0x1E, []),
    "SUM_FLOAT": (0x1F, [8, 8, 8]), "SUM_INT": (0x20, [8, 8, 8]), "BILLBOARD": (0x21, []),
    "HIDE": (0x22, []), "SET_HITBOX": (0x23, [16, 16]), "CMD_NOP_4": (0x24, [0, 0]),
    "DELAY_VAR": (0x25, [8]), "BEGIN_REPEAT_UNUSED": (0x26, [8]), "LOAD_ANIMATIONS": (0x27, [8, 32]),
    "ANIMATE": (0x28, [8]), "SPAWN_CHILD_WITH_PARAM": (0x29, [16, 32, 32]),
    "LOAD_COLLISION_DATA": (0x2A, [32]), "SET_HITBOX_WITH_OFFSET": (0x2B, [16, 16, 16]),
    "SPAWN_OBJ": (0x2C, [32, 32]), "SET_HOME": (0x2D, []), "SET_HURTBOX": (0x2E, [16, 16]),
    "SET_INTERACT_TYPE": (0x2F, [32]), "SET_OBJ_PHYSICS": (0x30, [16] * 6 + [0, 0]),
    "SET_INTERACT_SUBTYPE": (0x31, [32]), "SCALE": (0x32, [0, 16]), "PARENT_BIT_CLEAR": (0x33, [8, 32]),
    "ANIMATE_TEXTURE": (0x34, [8, 16]), "DISABLE_RENDERING": (0x35, []),
    "SET_INT_UNUSED": (0x36, [8, 32]), "SPAWN_WATER_DROPLET": (0x37, [32]),
}
ENDS_BEHAVIOR = {"RETURN", "GOTO", "END_LOOP", "BREAK", "BREAK_UNUSED", "DEACTIVATE"}
FIRST_SCRIPT = "const BehaviorScript bhv"


def geo_lines(source, name):
    lines = []
    for command, *args in source.arrays[name]:
        opcode, letters = GEO_MACROS[command]
        target = args[letters.index("a")].strip() if "a" in letters else None
        values = [source.value(a) for a in args[:len(letters)]] if letters else []
        named = {k: [v for l, v in zip(letters, values) if l == k] for k in "ltrydfsb"}
        line = f"{opcode:02X}"
        if named["d"]:
            line += f" L{named['l'][0]} {named['d'][0]:08X}"
        if named["t"]:
            line += " T" + ",".join(map(str, named["t"]))
        rotation = [0, named["y"][0], 0] if named["y"] else named["r"]
        if rotation:
            line += " R" + ",".join(map(str, rotation))
        if named["f"]:
            line += f" F{named['f'][0]:08X}"
        if named["s"]:
            line += f" S{named['s'][0]}"
        lines.append(line)
        if target:
            lines += geo_lines(source, target)
        if command in ("GEO_END", "GEO_RETURN") or named["b"] == [0]:
            break
    return lines


def behavior_text(tree, printing_macros):
    text = (tree / "data/behavior_data.c").read_text()
    head, tail = text.split(FIRST_SCRIPT, 1)
    macros = printing_macros({name: len(spec[1]) for name, spec in BEHAVIOR_MACROS.items()})
    return head + "\n".join(macros) + "\n" + FIRST_SCRIPT + tail


def behavior_lines(source, name):
    for command, *args in source.arrays[name]:
        opcode, widths = BEHAVIOR_MACROS[command]
        if command in ("GOTO", "CALL"):
            base, *words = args[0].split("+")
            args = [f"{base} + 4 * ({'+'.join(words) or 0})"]
        values = [source.value(re.sub(r"&\s*(?=[a-zA-Z_])", "", a)) & ((1 << w) - 1)
                  for a, w in zip(args, widths) if w]
        yield " ".join([f"{opcode:02X}"] + [f"{v:X}" for v in values])
        if command in ENDS_BEHAVIOR:
            break
