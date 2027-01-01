#!/usr/bin/env python3
"""Render the 12 px line icons of the design into coverage masks for the display server.

  tools/design/genicons.py [--chrome PATH] > gui/icons12.c
  tools/design/genicons.py [--chrome PATH] --scaled > gui/gfx_icondata_scaled.inc

The second form renders the same icons from the same shapes at the sizes they have at 90, 125 and 150 % of the
interface size (docs/ui-scale.md), packed (tools/atlaspack.py); gui/atlas_data.c includes it. Run both after changing an icon: the two files list the icons in one order.

The icons are the ones of the design boards: SVG shapes on a 12 x 12 grid, drawn with a 1.4 px stroke (the
logo is filled; its shape is logo.py). Each is rendered once by headless Chrome, the renderer that also makes the reference
pictures (design-refs.py), so the smoothing of an icon on screen is the smoothing of the design. The result
is one 12 x 12 table of 8-bit coverage per icon; include/icons.h draws it in any color. The icons that icon
buttons show (SMALL_ICONS) are rendered a second time at 10 px, the size the design gives them there, and
the file icons (FILE_ICONS) at 20, 28 and 36 px with a thinner line. The logo is also rendered at 20 px, for the
top bar, and at 28 px, for the 48 px tile of System Settings, About. All sizes are in one table.

To change or add an icon, edit ICONS below (keep it equal to the design), run the tool and commit the
generated file with it. Needs Google Chrome or Chromium, and Pillow.
"""
import os, subprocess, sys, tempfile
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import atlaspack  # noqa: E402
import logo  # noqa: E402

SIZE = 12
SMALL = 10
BAR_LOGO = 20                                               # the logo cell of the top bar: UI_DS_BAR_LOGO
# shown in icon buttons and 16 px tiles, at SMALL px
SMALL_ICONS = ("gear", "power", "back", "lock", "out", "logo", "files", "edit", "key", "apps", "up", "fwd", "net", "bell", "chart", "quick", "list", "grid", "pic", "zip", "note",
               "plus", "bin", "close", "dots", "sticky", "newfolder", "warn", "play", "pause", "sub",
               "box", "disc", "person", "heart", "clock", "bars", "prev", "next", "shuffle", "repeat", "queue", "share", "vol", "repeat1", "mute", "spk2", "speakers", "headphones", "screen",
               # Bluetooth: the devices' tiles, System Settings' tile
               "mouse", "keyboard", "phone", "bt",
                # the picture viewer and editor
                "zin", "zout", "fit", "rotl", "rotr", "fliph", "flipv", "undo", "redo", "pen", "line", "arrow", "rect", "oval", "text", "blur", "link", "full", "unfull", "down", "wall", "leader", "pdf", "fitw", "term", "info", "smile", "attach", "reply", "ticks", "belloff",
                # the networks of Wi-Fi
                "wifi", "wifi2", "wifi1", "wifidot")
# File icons: what stands for a file or folder on the desktop and in the views of Files, in the sizes those use.
# The design draws them with a thinner line, so that the large forms do not look heavy.
FILE_SIZES = (20, 28, 36)
FILE_STROKE = "0.9"
FILE_ICONS = ("files", "edit", "key", "note", "zip", "pic", "bin", "grid")
# Large, thin icons over the one line of an empty view (Camera: no camera, in use)
STATE_ICONS = ("camera", "camoff")
STATE_STROKE = "0.7"
CHROMES = ("google-chrome", "chromium", "chromium-browser",
           "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
# The cone and the waves of the speakers
SPEAKER = '<path d="M1 4h1.2L5.5 1v10L2.2 8H1z" fill="currentColor" stroke="none"/>'
WAVE_1 = "M7.3 4.3a2.4 2.4 0 0 1 0 3.4"
WAVE_2 = "M9 2.6a4.8 4.8 0 0 1 0 6.8"
# Wi-Fi: a dot and three arcs around it, the arcs drawn as many as the signal is strong
WIFI_DOT = '<circle cx="6" cy="9.6" r="1.2" fill="currentColor" stroke="none"/>'
WIFI_ARC = ("M4.02 7.62a2.8 2.8 0 0 1 3.96 0", "M2.39 5.99a5.1 5.1 0 0 1 7.22 0", "M0.77 4.37a7.4 7.4 0 0 1 10.46 0")
# name: the content of an <svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4">
BT_RUNE = '<path d="M3.5 4.6l5 3.6-2.4 2.4V1.6l2.4 2.4-5 3.6" stroke-width="1.1"/>'
ICONS = {
    "logo": f'<path fill="currentColor" stroke="none" fill-rule="evenodd" d="{logo.PATH}"/>',
    "files": '<path d="M1.5 3h3l1 1.5h5v5.5h-9z"/>',
    "term": '<path d="M1.5 2h9v8h-9z"/><path d="M3.5 5l1.5 1.5L3.5 8M6.5 8h2"/>',
    "gear": '<circle cx="6" cy="6" r="2"/><path d="M6 1v2M6 9v2M1 6h2M9 6h2M2.5 2.5l1.4 1.4M8.1 8.1l1.4 1.4M9.5 2.5L8.1 3.9M3.9 8.1L2.5 9.5"/>',
    "chart": '<path d="M1.5 10.5h9M3 8.5v-3M6 8.5v-6M9 8.5v-4"/>',
    "edit": '<path d="M2.5 1.5h5l2 2v7h-7z"/><path d="M4.5 5.5h3M4.5 7.5h3"/>',
    "key": '<circle cx="4" cy="6" r="2.2"/><path d="M6.2 6h4.3M9 6v2"/>',
    "wall": '<path stroke-width="1.2" d="M1 1.600h10v8.800h-10zM1 4.500h10M1 7.500h10M7.500 1.600v2.900M4.500 4.500v3M7.500 7.500v2.900"/>',
    "globe": '<circle cx="6" cy="6" r="4.5"/><path d="M1.5 6h9M6 1.5c-2 2.5-2 6.500 0 9M6 1.5c2 2.5 2 6.500 0 9"/>',
    "bell": '<path d="M3 8.500v-3a3 3 0 0 1 6 0v3l1 1h-8z"/>',
    "power": '<path d="M6 1.500v4M3.500 3.500a3.700 3.700 0 1 0 5 0"/>',
    "back": '<path d="M7.5 2.5L4 6l3.5 3.5"/>',
    "fwd": '<path d="M4.5 2.5L8 6 4.5 9.5"/>',
    "up": '<path d="M2.5 7.5L6 4l3.5 3.5"/>',
    "list": '<path d="M2 3h8M2 6h8M2 9h8"/>',
    "grid": '<path d="M2 2h3v3H2zM7 2h3v3H7zM2 7h3v3H2zM7 7h3v3H7z"/>',
    "quick": '<path d="M1.5 3.5h9M1.5 8.5h9"/><circle cx="4" cy="3.5" r="1.4" fill="currentColor"/><circle cx="8" cy="8.5" r="1.4" fill="currentColor"/>',
    "lock": '<path d="M3 5.5h6v5H3zM4.2 5.5V4a1.8 1.8 0 0 1 3.6 0v1.5"/>',
    "moon": '<path d="M9.5 7.5A4 4 0 0 1 4.5 2.5a4 4 0 1 0 5 5z"/>',
    "sun": '<circle cx="6" cy="6" r="2"/><path d="M6 1v1.5M6 9.500V11M1 6h1.500M9.500 6H11"/>',
    "vol": '<path d="M2 4.5h2l2.500-2v7L4 7.500H2zM8.500 4.200a2.500 2.500 0 0 1 0 3.600"/>',
    "info": '<circle cx="6" cy="6" r="4.500"/><path d="M6 5.500v3M6 3.500v.4"/>',
    "smile": '<circle cx="6" cy="6" r="4.500"/><path d="M4 7c.8 1.5 3.2 1.5 4 0M4.5 4.5v.4M7.5 4.5v.4" stroke-linecap="round"/>',
    "attach": '<path d="M8.5 3.5L4.5 7.5a1 1 0 0 0 1.5 1.5l4-4a2.2 2.2 0 0 0-3-3l-4.5 4.5a3.2 3.2 0 0 0 4.5 4.5L10 8"/>',
    "reply": '<path d="M5 3L2 6l3 3"/><path d="M2 6h5a3 3 0 0 1 3 3v1"/>',
    "ticks": '<path d="M.8 6.5L3.3 9 7.5 3.5M5.8 8.7l.3.3 4.7-5.5"/>',
    "belloff": '<path d="M3 8.5v-3a3 3 0 0 1 6 0v3l1 1h-8zM1.5 1.5l9 9"/>',
    "out": '<path d="M5 2H2.500v8H5M5 6h5.500M8.500 4l2 2-2 2"/>',
    "apps": '<path d="M2 2h2v2H2zM5 2h2v2H5zM8 2h2v2H8zM2 5h2v2H2zM5 5h2v2H5zM8 5h2v2H8zM2 8h2v2H2zM5 8h2v2H5zM8 8h2v2H8z"/>',
    "mem": '<path d="M3 3h6v6h-6zM4.5 1.2v1.8M7.5 1.2v1.8M4.5 9v1.8M7.5 9v1.8M1.2 4.5h1.8M1.2 7.5h1.8M9 4.5h1.8M9 7.5h1.8"/>',
    "box": '<path d="M1.5 3.5h9v7h-9zM1.5 3.5L3 1.5h6l1.5 2M6 1.5v4"/>',
    "net": '<path d="M4 2v8M2.500 3.500L4 2l1.500 1.500M8 10V2M6.500 8.500L8 10l1.500-1.500"/>',
    "bin": '<path d="M1.8 3.5h8.4M4.5 3.5V1.8h3v1.7M2.8 3.5l.6 6.8h5.2l.6-6.8M6 5.6v2.8"/>',
    "play": '<path d="M3.5 2v8l6-4z" fill="currentColor" stroke-linejoin="round"/>',
    "pause": '<path d="M4 2.2v7.6M8 2.2v7.6" stroke-width="2"/>',
    "prev": '<path d="M9.5 2.3v7.400L4.300 6z" fill="currentColor" stroke-linejoin="round"/><path d="M2.500 2v8"/>',
    "next": '<path d="M2.500 2.300v7.400L7.700 6z" fill="currentColor" stroke-linejoin="round"/><path d="M9.500 2v8"/>',
    "full": '<path d="M2 4.500V2h2.500M7.500 2H10v2.500M10 7.500V10H7.500M4.500 10H2V7.500"/>',
    "note": '<circle cx="3.700" cy="9" r="1.500" fill="currentColor"/><circle cx="8.700" cy="8" r="1.500" fill="currentColor"/><path d="M5.200 9V3l5-1.200V8"/>',
    "disc": '<circle cx="6" cy="6" r="4.500"/><circle cx="6" cy="6" r="1"/>',
    "person": '<circle cx="6" cy="4" r="2"/><path d="M2.200 10.500c0-4.500 7.600-4.500 7.600 0"/>',
    "heart": '<path d="M6 10C2 7 1.500 5.500 1.800 4a2.200 2.200 0 0 1 4.200-.5A2.200 2.200 0 0 1 10.200 4c.3 1.500-.2 3-4.200 6z"/>',
    "shuffle": '<path d="M1.500 3.500H3l5 5h2.500M1.500 8.500H3l1.300-1.300M6.700 4.800L8 3.500h2.500M9 2l1.500 1.500L9 5M9 7l1.500 1.500L9 10"/>',
    "repeat": '<path d="M2 6V3.500h8M8.500 2L10 3.500 8.500 5M10 6v2.500H2M3.500 7L2 8.500 3.500 10"/>',
    "share": '<circle cx="3" cy="6" r="1.6"/><circle cx="9" cy="2.8" r="1.6"/><circle cx="9" cy="9.2" r="1.6"/><path d="M4.4 5.3L7.6 3.5M4.4 6.7l3.2 1.8"/>',
    "queue": '<path d="M1.500 3h9M1.500 6h5M1.500 9h5M8.500 6v4l2.500-2z"/>',
    "plus": '<path d="M6 2v8M2 6h8"/>',
    "clock": '<circle cx="6" cy="6" r="4.500"/><path d="M6 3.500V6l2 1.200"/>',
    "bars": '<path d="M2.500 10V6M6 10V2M9.500 10V4.500" stroke-width="2"/>',
    "video": '<path d="M1.5 2.5h9v7h-9z"/><path d="M5 4.500v3L7.500 6z" fill="currentColor" stroke="none"/>',
    "sub": '<path d="M1.5 2.5h9v7h-9z"/><path d="M3.2 7.4h3M7.4 7.4h1.4"/>',
    "unfull": '<path d="M4.5 1.5v3h-3M7.5 10.5v-3h3M10.5 4.5h-3v-3M1.5 7.5h3v3"/>',
    "close": '<path d="M3 3l6 6M9 3L3 9"/>',
    "zip": '<path d="M2 2.5h8v7.5H2zM6 2.5v1M6 4.5v1M6 6.5v1"/>',
    "mouse": '<path d="M3.2 4.6a2.8 2.8 0 0 1 5.6 0v2.800a2.8 2.8 0 0 1-5.6 0zM6 1.8v2.8"/>',
    "pic": '<path d="M1.5 2.5h9v7h-9zM1.5 8l2.5-2.5 2 2 1.5-1.5 3 3"/><circle cx="7.8" cy="4.6" r="0.7"/>',
    "zin": '<circle cx="5" cy="5" r="3.2"/><path d="M7.5 7.5L10.500 10.500M3.500 5h3M5 3.500v3"/>',
    "zout": '<circle cx="5" cy="5" r="3.2"/><path d="M7.5 7.5L10.500 10.500M3.500 5h3"/>',
    "fit": '<path d="M1.500 4V2h2M8.500 2h2v2M10.500 8v2h-2M3.500 10h-2V8"/><path d="M4 4.500h4v3H4z" fill="currentColor" stroke="none"/>',
    "rotl": '<path d="M3 4.200a4 4 0 1 1-.8 3.300M3 1.500v2.900h2.900"/>',
    "rotr": '<path d="M9 4.200a4 4 0 1 0 .8 3.300M9 1.500v2.900H6.100"/>',
    "fliph": '<path d="M4.500 2.500v7H1z" fill="currentColor"/><path d="M7.500 2.500v7H11z"/>',
    "flipv": '<path d="M2.500 4.500h7V1z" fill="currentColor"/><path d="M2.500 7.500h7V11z"/>',
    "undo": '<path d="M2 4.500h5.500a2.500 2.500 0 0 1 0 5H4M4 2.500l-2 2 2 2"/>',
    "redo": '<path d="M10 4.500H4.500a2.500 2.500 0 0 0 0 5H8M8 2.500l2 2-2 2"/>',
    "pen": '<path d="M2 10l.7-2.700L8 2l2 2-5.300 5.300z"/>',
    "line": '<path d="M2 10L10 2"/>',
    "arrow": '<path d="M2 10L10 2M5.500 2H10v4.500"/>',
    "rect": '<path d="M2 3h8v6H2z"/>',
    "oval": '<circle cx="6" cy="6" r="4"/>',
    "text": '<path d="M2.500 3.500V2h7v1.500M6 2v8M4.500 10h3"/>',
    "blur": '<path d="M2 2h2.700v2.700H2zM7.300 2H10v2.700H7.300zM4.700 4.700h2.600v2.600H4.700zM2 7.300h2.700V10H2zM7.300 7.300H10V10H7.300z" fill="currentColor" stroke="none"/>',
    "link": '<path d="M5 3.500H3.500a2.500 2.500 0 0 0 0 5H5M7 3.500h1.500a2.500 2.500 0 0 1 0 5H7M4 6h4"/>',
    "leader": '<g fill="currentColor" stroke="none"><ellipse cx="2.1" cy="5.6" rx="1.15" ry="1.45"/><ellipse cx="4.6" cy="2.9" rx="1.2" ry="1.6"/><ellipse cx="7.4" cy="2.9" rx="1.2" ry="1.6"/><ellipse cx="9.9" cy="5.6" rx="1.15" ry="1.45"/><path d="M6 5.9c1.7 0 3.4 2 3.4 3.5 0 1-.8 1.5-1.7 1.5-.7 0-1.1-.3-1.7-.3s-1 .3-1.7.3c-.9 0-1.7-.5-1.7-1.5C2.6 7.9 4.3 5.9 6 5.9z"/></g>',
    "pdf": '<path d="M2.5 1.5h4.500l2.500 2.500v6.500h-7zM6.500 1.500v3h3"/><path d="M4 7h4v2H4z" fill="currentColor"/>',
    "fitw": '<path d="M1.5 2v8M10.5 2v8M3.5 6h5M5 4.5L3.5 6 5 7.5M7 4.5L8.5 6 7 7.5"/>',
    "down": '<path d="M3 4.500L6 7.500 9 4.500"/>',
    "eject": '<path d="M2.500 6.500L6 2.500l3.500 4zM2.500 9.500h7"/>',
    "camera": '<path d="M1.500 3.700h2l1-1.700h3l1 1.700h2v6.300h-9z"/><circle cx="6" cy="6.700" r="1.500"/>',
    "camoff": '<path d="M3.800 3.200l.8-1.200h2.800l1 1.500h2.100v5.800M8.800 9.800h-7.300v-6.300h.8M1.300 1.300l9.400 9.400"/><path d="M4.700 5.300a1.900 1.900 0 0 0 2.600 2.700"/>',
    "pin": '<path d="M4 1.5h4M4.8 1.5v4L3 7.8h6L7.2 5.5v-4M6 7.8v3"/>',
    "dots": '<path d="M2.5 6h.1M6 6h.1M9.5 6h.1" stroke-linecap="round" stroke-width="2"/>',
    "sticky": '<path d="M2 2h8v5.5L7.5 10H2z"/><path d="M7.5 10V7.5H10"/>',
    "newfolder": '<path d="M1.5 3h3l1 1.5h5v5.5h-9z"/><path d="M6 5.8v3M4.5 7.3h3"/>',
    "warn": '<path d="M6 1.800L10.800 10.200H1.200z" stroke-linejoin="round"/><path d="M6 5v2.500M6 8.400v.6"/>',
    "repeat1": '<path d="M2 6V3.500h8M8.500 2L10 3.500 8.500 5M10 6v2.500H2M3.500 7L2 8.500 3.500 10" stroke-linecap="round"/>'
               '<path d="M6 4.900v2.300" stroke-width="1.6" stroke-linecap="round"/>',
    "mute": '<path d="M1 4.5h2l2-2v7l-2-2H1z" stroke-linejoin="round"/><path d="M7.5 4l3.5 4M11 4l-3.5 4" stroke-width="1.2" stroke-linecap="round"/>',
    # the privacy signs of the top bar and the lock screen (docs/privacy-indicator.md)
    "cam": '<path d="M1.500 3.500h6v5h-6z"/><path d="M7.500 5.800L10.500 4v4L7.500 6.200" stroke-linejoin="round"/>',
    "mic": '<path d="M6 2.200v3.300" stroke-width="3" stroke-linecap="round"/>'
           '<path d="M2.700 5.500a3.300 3.300 0 0 0 6.600 0M6 8.800v2" stroke-width="1.200"/>',
    "window": '<path d="M1.500 2h9v8h-9zM1.500 4.500h9"/>',
    "check": '<path d="M2.500 6.200L5 8.700 9.500 3.500"/>',
    # the sound control's speakers: a filled cone with no, one or two waves, or a cross
    "spk0": SPEAKER,
    "spk1": SPEAKER + f'<path d="{WAVE_1}" stroke-width="1.2"/>',
    "spk2": SPEAKER + f'<path d="{WAVE_1}{WAVE_2}" stroke-width="1.2"/>',
    "spkmute": SPEAKER + '<path d="M7.5 4l3.5 4M11 4l-3.5 4" stroke-width="1.2"/>',
    # the outputs' tiles, and the mark of the one in use
    "speakers": '<path d="M2.5 1.5h7v9h-7z"/><circle cx="6" cy="7.3" r="1.5"/>'
                '<path d="M6 3.6v.1" stroke-linecap="round" stroke-width="1.6"/>',
    "headphones": '<path d="M1.8 8V6a4.2 4.2 0 0 1 8.4 0v2"/><path d="M2.3 7.2v3M9.7 7.2v3" stroke-width="2.2"/>',
    "tick": '<path d="M2 6.3l2.7 2.7L10 3.2"/>',
    "screen": '<path d="M1.500 2.200h9v6h-9zM4 10.500h4"/>',
    "nosound": '<path d="M1 4h1.2L7 8.8V11L3.5 8H1zM4.6 3.06L7 1v4.46z" fill="currentColor" stroke="none"/><path d="M1 1l10 10" stroke-width="1.2"/>',
    # the bar and the networks: the full sign and its weaker forms; the dim parts are the full sign drawn first
    "wifi": WIFI_DOT + f'<path d="{"".join(WIFI_ARC)}"/>',
    "wifi2": WIFI_DOT + f'<path d="{"".join(WIFI_ARC[:2])}"/>',
    "wifi1": WIFI_DOT + f'<path d="{WIFI_ARC[0]}"/>',
    "wifidot": WIFI_DOT,
    "wifislash": '<path d="M1.5 1.5l9 9"/>',
    "cols": '<path d="M1.5 2.5h9v7h-9zM4.5 2.5v7M7.5 2.5v7"/>',
    # Bluetooth: on, a device connected, and the stroke drawn over "bt" when it is off; the devices' tiles
    "bt": BT_RUNE,
    "btdev": BT_RUNE + '<path d="M.9 6h.4M10.7 6h.4" stroke-linecap="round" stroke-width="1.6"/>',
    "btstrike": '<path d="M2.3 1.3l8.2 9.2" stroke-width="1.2"/>',
    "keyboard": '<path d="M1 3h10v6H1zM4.5 7h3"/>',
    "phone": '<path d="M3.3.8h5.4v10.4H3.3zM6 9.2h1.6"/>',
}
# Marks that exist at one large size only, drawn over a picture: the play button of Files' preview.
MARKS = {
    "playmark": '<path d="M4 2.5v7l5.5-3.5z" fill="currentColor" stroke="none"/>',
}
MARK_SIZE = 28
# Masks drawn by hand, for a shape that the renderer smears at a small size: (name, size) to one string per row.
# '#' is full coverage, '+' is half, '.' is none. Each one replaces the rendered mask.
HAND = {
    # warn: rendered at 10 px, the mark runs into the sides of the triangle and the dot is lost
    ("warn", SMALL): ("....##....",
                      "...+##+...",
                      "...#..#...",
                      "..#+##+#..",
                      "..#.##.#..",
                      ".#+.##.+#.",
                      ".#......#.",
                      "#+..##..+#",
                      "#........#",
                      "##########"),
    # smile: rendered at 10 px, the eyes run into the mouth
    ("smile", SMALL): ("...####...",
                       ".##....##.",
                       ".#......#.",
                       "#..#..#..#",
                       "#..#..#..#",
                       "#........#",
                       "#.#....#.#",
                       ".#.####.#.",
                       ".##....##.",
                       "...####..."),
    # rendered at 10 px, the loops of the clip fill up, the two ticks blur into one and the slash hides the bell
    ("attach", SMALL): ("......###.",
                        ".....#...#",
                        "....#..#.#",
                        "...#..#..#",
                        "..#..#..#.",
                        ".#..#..#..",
                        "#..#..#...",
                        "#..+.#....",
                        "#....#....",
                        ".####....."),
    ("ticks", SMALL): ("..........",
                       "..........",
                       "......#..#",
                       ".....#+.#+",
                       "#...#+.#+.",
                       "+#.#+.#+..",
                       ".+#+.#+...",
                       "..+...+...",
                       "..........",
                       ".........."),
    ("belloff", SMALL): ("#.........",
                         ".#.###....",
                         "..#...#...",
                         "..##...#..",
                         "..#.#..#..",
                         "..#..#.#..",
                         "..#...##..",
                         ".+.....#..",
                         "#########.",
                         ".........#"),
}


def find_chrome(arg):
    for c in ([arg] if arg else []) + list(CHROMES):
        if os.path.exists(c) or subprocess.run(["which", c], capture_output=True).returncode == 0:
            return c
    sys.exit("genicons: no Chrome found; pass --chrome PATH")


def render(chrome, names, size, stroke="1.4"):
    """The named icons in one row at `size` px, white on black; returns the picture."""
    svgs = "".join(f'<svg width="{size}" height="{size}" viewBox="0 0 12 12" fill="none" stroke="currentColor" '
                   f'stroke-width="{stroke}" style="display:block;float:left">{(ICONS | MARKS)[n]}</svg>' for n in names)
    w = size * len(names)
    with tempfile.TemporaryDirectory() as tmp:
        page, png = os.path.join(tmp, "icons.html"), os.path.join(tmp, "icons.png")
        with open(page, "w", encoding="utf-8") as f:
            f.write('<!DOCTYPE html><html><head><meta charset="utf-8"><style>body{margin:0;background:#000;'
                    f'color:#fff;width:{w}px}}</style></head><body>{svgs}</body></html>')
        subprocess.run([chrome, "--headless=new", "--no-sandbox", "--disable-gpu", "--hide-scrollbars",
                        "--force-device-scale-factor=1", f"--window-size={max(w, 500)},{size * 4}",
                        f"--screenshot={png}", "file://" + page], check=True, capture_output=True, timeout=120)
        return Image.open(png).convert("L").crop((0, 0, w, size))


def masks(out, rows, chrome, names, size, stroke="1.4"):
    """Append the coverage of the named icons at `size` px as C arrays, and their rows of the one table."""
    row = render(chrome, names, size, stroke)
    for n, name in enumerate(names):
        px = list(row.crop((n * size, 0, (n + 1) * size, size)).getdata())
        if (name, size) in HAND:
            px = [{"#": 255, "+": 128, ".": 0}[c] for line in HAND[name, size] for c in line]
        out.append(f"static const uint8_t m{size}_{name}[{size} * {size}] = {{")
        for y in range(size):
            out.append("    " + ",".join(f"{v:3d}" for v in px[y * size:(y + 1) * size]) + ",")
        out.append("};")
        rows.append(f'    {{ "{name}", {size}, m{size}_{name} }},')
    out.append("")


# The icons of the table, in its order: (names, size, stroke)
def groups():
    out = [(list(ICONS), SIZE, "1.4"), (list(SMALL_ICONS), SMALL, "1.4")]     # ICONS first: icon12_name() counts on it
    out += [(list(FILE_ICONS), size, FILE_STROKE) for size in FILE_SIZES]
    out += [(list(STATE_ICONS), 28, STATE_STROKE), (["logo"], BAR_LOGO, "1.4"),     # larger than the others of the bar
            (["logo"], 28, "1.4"), (list(MARKS), MARK_SIZE, "1.4")]           # the About page's tile
    return out


def scaled(chrome):
    """The masks at 90, 125 and 150 %, one block, packed. The sizes are rounded as gfx_px() rounds them."""
    blob = bytearray()
    for percent in (90, 125, 150):
        for names, size, stroke in groups():
            real = (size * percent + 50) // 100
            row = render(chrome, names, real, stroke)
            for n in range(len(names)):
                blob += bytes(row.crop((n * real, 0, (n + 1) * real, real)).getdata())
    packed_masks(bytes(blob))


def packed_masks(blob):
    print("/* Generated by tools/design/genicons.py --scaled. Do not edit. Included by atlas_data.c.")
    print(" * The icon masks of 90, 125 and 150 %, packed; the logo among them: see NOTICE.md. */")
    print("\n".join(atlaspack.c_array("icons_scaled", blob)))
    print("const struct gfx_packed gfx_packed_icons = { icons_scaled, sizeof(icons_scaled), %d, 0x%08x, {{0}} };"
          % (len(blob), atlaspack.checksum(blob)))


def main():
    a = sys.argv[1:]
    chrome = None
    if "--chrome" in a:
        i = a.index("--chrome"); chrome = a[i + 1]; del a[i:i + 2]
    chrome = find_chrome(chrome)
    if "--scaled" in a:
        scaled(chrome)
        return
    out = ["/* Generated by tools/design/genicons.py from the icons of the design. Do not edit.",
           " * The m10_logo, m12_logo, m20_logo and m28_logo tables are the MeoOS logo: see NOTICE.md. */",
           '#include "icons.h"', ""]
    rows = []
    for names, size, stroke in groups():
        masks(out, rows, chrome, names, size, stroke)
    out += ["/* One table for every size: an icon is a name, its size and size * size bytes of coverage */",
            "static const struct { const char *name; uint8_t size; const uint8_t *mask; } icons[] = {"] + rows + ["};", "",
            f"#define COUNT12 {len(ICONS)}", "",
            "static bool same(const char *a, const char *b)",
            "{",
            "    while (*a && *a == *b) { a++; b++; }",
            "    return !*a && !*b;",
            "}", "",
            "const uint8_t *icon_mask(int size, const char *name)",
            "{",
            "    for (unsigned i = 0; i < sizeof(icons) / sizeof(icons[0]); i++)",
            "        if (icons[i].size == size && same(icons[i].name, name)) return icons[i].mask;",
            "    return 0;",
            "}", "",
            "/* At another interface size the icon has a mask of its own at the real size, in gfx_icons_scaled: for",
            " * each of 90, 125 and 150 % the masks of the table above, in its order */",
            "static const uint8_t *scaled_mask(int size, const char *name, int percent, int *real)",
            "{",
            "    const uint8_t *at = *gfx_atlas_failed & GFX_ATLAS_ICONS ? 0",
            "                      : __atomic_load_n(&gfx_icons_scaled, __ATOMIC_ACQUIRE);",
            "    static const int PERCENT[GFX_SCALED_COUNT] = { 90, 125, 150 };",
            "    for (int k = 0; at && k < GFX_SCALED_COUNT; k++)",
            "        for (unsigned i = 0; i < sizeof(icons) / sizeof(icons[0]); i++) {",
            "            int n = gfx_px(icons[i].size, PERCENT[k]);",
            "            if (PERCENT[k] == percent && icons[i].size == size && same(icons[i].name, name)) { *real = n; return at; }",
            "            at += n * n;",
            "        }",
            "    return 0;",
            "}", "",
            "void icon_draw(struct gfx_surface *s, int size, const char *name, int x, int y, uint32_t color)",
            "{",
            "    const uint8_t *mask = icon_mask(size, name);",
            "    unsigned alpha = color >> 24;",
            "    if (s->scale && s->scale != 100) {",
            "        int real;",
            "        const uint8_t *big = scaled_mask(size, name, s->scale, &real);",
            "        if (big) {",
            "            gfx_mask_real(s, gfx_px(x, s->scale), gfx_px(y, s->scale), real, real, big, color);",
            "            return;",
            "        }",
            "    }",
            "    for (int j = 0; mask && j < size; j++)",
            "        for (int i = 0; i < size; i++) {",
            "            unsigned a = mask[j * size + i] * alpha / 255;",
            "            /* a cell, not a line, for an icon that has no mask at the surface's size */",
            "            if (a) gfx_cells(s, x + i, y + j, 1, 1, (uint32_t)a << 24 | (color & 0xFFFFFFu));",
            "        }",
            "}", "",
            "/* What the masks of the other sizes take, unpacked: the scaled block must be of this very table */",
            "unsigned icon_scaled_bytes(void)",
            "{",
            "    static const int PERCENT[GFX_SCALED_COUNT] = { 90, 125, 150 };",
            "    unsigned bytes = 0;",
            "    for (int k = 0; k < GFX_SCALED_COUNT; k++)",
            "        for (unsigned i = 0; i < sizeof(icons) / sizeof(icons[0]); i++)",
            "            bytes += (unsigned)(gfx_px(icons[i].size, PERCENT[k]) * gfx_px(icons[i].size, PERCENT[k]));",
            "    return bytes;",
            "}", "",
            "const char *icon12_name(int i)",
            "{",
            "    return i >= 0 && i < COUNT12 ? icons[i].name : 0;",
            "}"]
    print("\n".join(out))


if __name__ == "__main__":
    main()
