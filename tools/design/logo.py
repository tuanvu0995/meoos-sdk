"""The MeoOS logo, the one source of every copy of it in the tree (docs/design-system.md, "Name and logo").

One path on a 12 x 12 grid, filled with the even-odd rule and never stroked: a stroke would close the eyes and the
gap by the tail. The first subpath is the body, the others are the eyes. Used by genicons.py (gui/icons12.c),
genbootlogo.py (gui/splash_logo.c) and genwallpapercat.py (the cat of the Hills wallpaper): run the three after
changing it.

The MeoOS logo: Copyright (C) 2026 Pixalab Team. Not under the AGPL or MIT licence; see NOTICE.md.
"""
BODY = (
    "M0.5 6C0.5 4.5 1 2.875 1.75 1.562Q2.062 1.062 2.562 1.5L3.812 2.562Q4.5 2.375 5.25 2.625L6.188 1.812"
    "Q6.75 1.375 6.938 2C7.188 2.812 7.25 3.375 7.162 4C8.125 2.938 10.938 2.788 11.375 4.862"
    "A5.5 5.5 0 0 1 3.938 11.1A0.562 0.562 0 0 1 4.362 10.062A4.375 4.375 0 0 0 9.15 9.037"
    "A0.325 0.325 0 0 0 8.675 8.588A3.725 3.725 0 0 1 4.85 9.537C4.362 9.35 3.85 9.188 3.438 9.662"
    "C2.875 10.375 2.275 10.137 1.613 9.312A5.5 5.5 0 0 1 0.5 6Z"
)
EYES = (
    "M1.913 5.25a1.025 1.025 0 1 0 2.05 0a1.025 1.025 0 1 0 -2.05 0Z"
    "M4.825 5.188a0.8 0.8 0 1 0 1.6 0a0.8 0.8 0 1 0 -1.6 0Z"
)
PATH = BODY + EYES
