# Notices

Copyright (C) 2026 Pixalab Team. The SenOS App SDK is under the MIT licence ([LICENSE](LICENSE)): the libraries
that end up inside apps and the tools (`senapp`, `tools/`). What follows keeps its own terms.

## The SenOS name and logo

The logo artwork is **Copyright (C) 2026 Pixalab Team** and is **not** under the MIT licence. You may copy and
distribute it unchanged as part of an unmodified SenOS and of programs built with this SDK, which carries it in
its icon table, and use it, and the name SenOS, to refer to SenOS. A changed version of SenOS or of this SDK
uses a name and a logo of its own. No trademark right is granted.

| File | What is the logo in it |
|---|---|
| `tools/design/logo.py` | the whole file: the source of the shape |
| `gui/icons12.c` | the tables `m10_logo`, `m12_logo`, `m20_logo` and `m28_logo` |

## Third-party components

| Component | Where | Licence |
|---|---|---|
| Monocypher | `third_party/monocypher` | BSD-2-Clause or CC0 (`LICENCE.md`) |
| JetBrains Mono typeface (glyph bitmaps made by `tools/genfont.py`; no font program) | `gui/gfx_fontdata.c`, `third_party/fonts/JetBrainsMono-OFL.txt` | SIL Open Font License 1.1 |
| Unicode Character Database 13.0.0 (width tables derived from it) | `lib/utf8.c`, `third_party/licenses/Unicode-3.0.txt` | Unicode License V3 |
| Mesa interface declarations (sync calls) | `include/gpu_abi.h` | MIT, with the copyright notices in the file |

Not in the repository, linked into apps by the toolchain: the GCC runtime library (GPL-3.0-or-later with the GCC
Runtime Library Exception) and Rust's `core`, `alloc` and `compiler_builtins` (MIT or Apache-2.0).
