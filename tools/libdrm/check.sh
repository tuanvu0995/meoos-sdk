#!/bin/sh
# Checks libdrm where it is built (docs/libdrm.md): it exports what upstream's does, no more and no less, and the
# table of format modifiers is the one the header makes. tools/libdrm/check.sh <compiler for Linux> [its options]
set -eu
src=$(cd "$(dirname "$0")" && pwd)
up=$src/../../third_party/libdrm
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
"$src/build.sh" "$out/libdrm.so.2" "$@"
"${NM:-nm}" -D --defined-only "$out/libdrm.so.2" | awk '{ print $3 }' | LC_ALL=C sort > "$out/have"
LC_ALL=C sort "$up/core-symbols.txt" | diff - "$out/have"
python3 "$up/gen_table_fourcc.py" "$up/include/drm/drm_fourcc.h" "$out/table.h"
cmp "$out/table.h" "$up/generated_static_table_fourcc.h"
echo "libdrm: $(wc -l < "$out/have") symbols, as upstream"
