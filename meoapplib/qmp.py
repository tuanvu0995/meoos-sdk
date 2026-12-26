"""QEMU's control protocol (QMP) over a Unix socket: screen dump, pointer and keyboard events, quit."""
import json
import socket
import time

from .errors import MeoError

# Characters to QEMU key names (QKeyCode). The second table needs Shift. US layout, as the OS's keyboard driver.
_PLAIN = {" ": "spc", "\n": "ret", "\t": "tab", "-": "minus", "=": "equal", "[": "bracket_left", "]": "bracket_right",
          "\\": "backslash", ";": "semicolon", "'": "apostrophe", "`": "grave_accent", ",": "comma", ".": "dot", "/": "slash"}
_SHIFT = {"!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0",
          "_": "minus", "+": "equal", "{": "bracket_left", "}": "bracket_right", "|": "backslash", ":": "semicolon",
          '"': "apostrophe", "~": "grave_accent", "<": "comma", ">": "dot", "?": "slash"}
# Names accepted by `key`, besides single characters and f1-f12.
KEY_NAMES = {"enter": "ret", "return": "ret", "tab": "tab", "esc": "esc", "escape": "esc", "space": "spc",
             "backspace": "backspace", "delete": "delete", "left": "left", "right": "right", "up": "up", "down": "down",
             "home": "home", "end": "end", "pageup": "pgup", "pagedown": "pgdn"}
MODIFIERS = {"ctrl": "ctrl", "shift": "shift", "alt": "alt"}
EVENT_GAP = 0.03        # seconds between input events, so the guest sees them as separate reports


def char_keys(ch):
    """The key names that type one character: [key] or ['shift', key]. None if it cannot be typed."""
    if ch.isascii() and ch.isalnum():
        return ["shift", ch.lower()] if ch.isupper() else [ch]
    if ch in _PLAIN:
        return [_PLAIN[ch]]
    if ch in _SHIFT:
        return ["shift", _SHIFT[ch]]
    return None


def parse_key(spec):
    """'ctrl+s', 'enter', 'A', 'f5' -> list of QEMU key names, modifiers first."""
    parts = spec.split("+") if len(spec) > 1 else [spec]
    keys = []
    for p in parts[:-1]:
        if p.lower() not in MODIFIERS:
            raise MeoError("bad-key", "unknown modifier %r in %r" % (p, spec), "modifiers are: ctrl, shift, alt", 2)
        keys.append(MODIFIERS[p.lower()])
    last = parts[-1]
    low = last.lower()
    if low in KEY_NAMES:
        keys.append(KEY_NAMES[low])
    elif len(low) in (2, 3) and low[0] == "f" and low[1:].isdigit() and 1 <= int(low[1:]) <= 12:
        keys.append(low)
    elif len(last) == 1 and char_keys(last):
        keys += char_keys(last) if not keys else [char_keys(last)[-1]]
    else:
        raise MeoError("bad-key", "unknown key %r" % spec,
                       "use a character, f1-f12, or one of: " + ", ".join(sorted(KEY_NAMES)) + "; combine with ctrl+ shift+ alt+", 2)
    return keys


class Qmp:
    """One connection to a QEMU's QMP socket. Use as a context manager."""

    def __init__(self, path, timeout=10):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(timeout)
        self.sock.connect(path)
        self.buf = b""
        self._read()                                    # the greeting
        self.command("qmp_capabilities")

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.sock.close()

    def _read(self):
        while b"\n" not in self.buf:
            data = self.sock.recv(65536)
            if not data:
                raise OSError("QEMU closed the control connection")
            self.buf += data
        line, self.buf = self.buf.split(b"\n", 1)
        return json.loads(line)

    def command(self, name, **arguments):
        self.sock.sendall(json.dumps({"execute": name, "arguments": arguments}).encode() + b"\n")
        while True:
            msg = self._read()
            if "return" in msg:
                return msg["return"]
            if "error" in msg:
                raise OSError("QEMU refused %s: %s" % (name, msg["error"].get("desc", "")))

    def _events(self, events):
        self.command("input-send-event", events=events)
        time.sleep(EVENT_GAP)

    def press(self, keys):
        """Press the keys in order, release them in reverse order."""
        for down in (True, False):
            for k in (keys if down else reversed(keys)):
                self._events([{"type": "key", "data": {"down": down, "key": {"type": "qcode", "data": k}}}])

    def move(self, x, y, width, height):
        """Move the pointer to a screen pixel (the tablet reports 0-32767 on both axes)."""
        self._events([{"type": "abs", "data": {"axis": "x", "value": x * 32767 // max(1, width - 1)}},
                      {"type": "abs", "data": {"axis": "y", "value": y * 32767 // max(1, height - 1)}}])

    def button(self, name, down):
        self._events([{"type": "btn", "data": {"down": down, "button": name}}])
