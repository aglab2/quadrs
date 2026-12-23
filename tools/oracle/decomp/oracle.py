"""Ground truth for decomp ROMs, taken from the HackerSM64 build that produced the ROM.

The original Quad64 cannot open these ROMs, so expected values come from the linker symbols in
sm64.elf and from the uncompressed .bin files that the build packed into the ROM.
Usage: oracle.py <build dir, e.g. HackerSM64/build/us_n64>
"""

import hashlib
import pathlib
import sys

from levels import behavior_rows, level_rows, symbols


def main():
    build = pathlib.Path(sys.argv[1]).resolve()
    rom = (build / "sm64.z64").read_bytes()
    sym = symbols(build / "sm64.elf")

    def row(*fields):
        print("\t".join(str(f) for f in fields))

    def rom_range(name):
        return [f"{sym[f'_{name}SegmentRom{end}']:08X}" for end in ("Start", "End")]

    row("rom", hashlib.sha1(rom).hexdigest())
    row("scripts", *rom_range("scripts"), f"{sym['level_main_scripts_entry']:08X}")
    row("segment2", *rom_range("segment2_yay0"))
    row("skybox", f"{sym['geo_skybox_main']:08X}")

    for packed in sorted(build.rglob("*.szp")):
        data = packed.read_bytes()
        at = rom.find(data)
        if at < 0:
            continue
        plain = packed.with_suffix(".bin").read_bytes()
        name = packed.relative_to(build).with_suffix("")
        row(f"block:{at:08X}", len(plain), hashlib.sha1(plain).hexdigest(), name)

    for fields in level_rows(build.parent.parent, build, sym):
        row(*fields)
    for fields in behavior_rows(build.parent.parent, build, sym):
        row(*fields)


main()
