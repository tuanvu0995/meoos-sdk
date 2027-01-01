#!/bin/sh
# Builds libdrm.so.2 (docs/libdrm.md): tools/libdrm/build.sh <result> <compiler> [its options]
set -eu
src=$(cd "$(dirname "$0")" && pwd)
up=$src/../../third_party/libdrm
out=$1
shift
"$@" -O2 -Wall -Wextra -Wno-unused-parameter -Wno-unused-function -Wno-unused-but-set-variable -Wno-unused-result \
    -shared -fPIC -fno-semantic-interposition -ffunction-sections -fdata-sections -I"$up" -I"$up/include/drm" \
    -s -Wl,--gc-sections -Wl,-Bsymbolic -Wl,-z,now -Wl,--version-script="$src/libdrm.map" -Wl,-soname,libdrm.so.2 \
    -o "$out" "$src/libdrm.c"
