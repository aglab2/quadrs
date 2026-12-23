#!/usr/bin/env bash
# Builds HackerSM64 once per compression format, in a copy, so that HackerSM64/build stays untouched.
# Usage: build_variants.sh <HackerSM64 dir> <output dir>
set -euo pipefail
src=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

rsync -a --exclude=/build --exclude='/tools/*.exe' --exclude='/tools/audiofile/*.o' \
    --exclude='/tools/audiofile/*.a' "$src/" "$work/"
cd "$work"
for format in lz4t mio0 yay0 gzip rnc1 rnc2 uncomp; do
    rm -rf build
    make -j"$(nproc)" COLOR=0 COMPRESS=$format > "$out/$format.log" 2>&1 ||
        { tail -20 "$out/$format.log"; exit 1; }
    rsync -am --delete --include='*/' --include=sm64.z64 --include=sm64.elf --include='*.szp' \
        --include='*.bin' --exclude='*' build/us_n64/ "$out/$format/"
    rm "$out/$format.log"
    echo "$format: $(sha1sum < "$out/$format/sm64.z64" | cut -d' ' -f1)"
done
