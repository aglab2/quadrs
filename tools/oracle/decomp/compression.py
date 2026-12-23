"""Ground truth for the compression formats of HackerSM64: the files each build packed into its ROM.

Usage: compression.py <dir made by build_variants.sh>
"""

import hashlib
import pathlib
import sys

from levels import symbols


def main():
    for build in sorted(p for p in pathlib.Path(sys.argv[1]).iterdir() if p.is_dir()):
        rom = (build / "sm64.z64").read_bytes()
        sym = symbols(build / "sm64.elf")

        def row(kind, *fields):
            print("\t".join([f"{build.name}:{kind}", *map(str, fields)]))

        row("rom", hashlib.sha1(rom).hexdigest())
        row("segment2", *(f"{sym[f'_segment2_yay0SegmentRom{end}']:08X}" for end in ("Start", "End")))
        for packed in sorted(build.rglob("*.szp")):
            at = rom.find(packed.read_bytes())
            if at < 0:
                continue
            plain = packed.with_suffix(".bin").read_bytes()
            name = packed.relative_to(build).with_suffix("")
            row(f"block:{at:08X}", len(plain), hashlib.sha1(plain).hexdigest(), name)


main()
