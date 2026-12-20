#!/bin/sh
# Regenerate golden data from the ORIGINAL C# Quad64 code.
# Usage: tools/oracle/gen_golden.sh <area> <rom.z64>     (needs mono's mcs)
# Writes quad64-sm64/golden/<area>.tsv. The oracle gets <rom> and the area dir as args. Area dir tools/oracle/<area>/ holds Oracle.cs and
# sources.txt (paths of orig/ files to compile in, relative to the area dir, one per line) and
# optionally refs.txt (extra assembly references, e.g. System.Drawing, one per line; paths relative to the area dir are allowed).
set -e
here=$(cd "$(dirname "$0")" && pwd)
area=$1; rom=$2
dir="$here/$area"
srcs=$(while read -r s; do [ -n "$s" ] && echo "$dir/$s"; done < "$dir/sources.txt")
refs=""
if [ -f "$dir/refs.txt" ]; then refs=$(while read -r r; do [ -n "$r" ] && { [ -f "$dir/$r" ] && echo "-r:$dir/$r" || echo "-r:$r"; }; done < "$dir/refs.txt"); fi
out=$(mktemp -d)
mcs -out:"$out/oracle.exe" $refs "$dir/Oracle.cs" $srcs
mono "$out/oracle.exe" "$rom" "$dir" > "$here/../../quad64-sm64/golden/$area.tsv"
echo "wrote quad64-sm64/golden/$area.tsv ($(wc -l < "$here/../../quad64-sm64/golden/$area.tsv") rows)"
