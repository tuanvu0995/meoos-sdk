#!/usr/bin/env python3
"""Fail when a header of the interface between kernel and programs changed and the lock was not renewed.

usage: abi-check.py            check
       abi-check.py --update   after deciding whether include/c3os_abi.h needs a new number

tools/abi.lock holds the interface version and a SHA-256 of every header of the interface, comments and spacing
left out. A system app updated on its own states that version (docs/app-kernel-split.md)."""
import hashlib
import os
import re
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
LOCK = os.path.join(ROOT, 'tools', 'abi.lock')
HEADERS = ['include/alarm.h', 'include/camera.h', 'include/c3os_syscall.h', 'include/disk_abi.h', 'include/display.h', 'include/gpu_abi.h',
           'include/handoff.h',
           'include/netapi.h', 'include/netinfo.h', 'include/notify.h', 'include/pkg.h', 'include/pty_syscall.h',
           'include/sandbox.h', 'include/session_syscall.h', 'include/settings.h', 'include/svc_syscall.h',
           'include/win.h', 'arch/arm64/abi.h', 'arch/x86_64/abi.h']


def current():
    with open(os.path.join(ROOT, 'include', 'c3os_abi.h'), encoding='utf-8') as f:
        lines = ['version ' + re.search(r'#define C3_ABI_VERSION (\d+)u', f.read()).group(1)]
    for path in HEADERS:
        with open(os.path.join(ROOT, path), encoding='utf-8') as f:
            code = re.sub(r'/\*.*?\*/|//[^\n]*', ' ', f.read(), flags=re.S)
        lines.append('%s %s' % (hashlib.sha256(' '.join(code.split()).encode()).hexdigest(), path))
    return '\n'.join(lines) + '\n'


def main():
    now = current()
    if sys.argv[1:] == ['--update']:
        with open(LOCK, 'w', encoding='utf-8') as f:
            f.write(now)
        return 0
    with open(LOCK, encoding='utf-8') as f:
        before = f.read()
    if now == before:
        return 0
    changed = sorted(set(now.splitlines()) - set(before.splitlines()))
    print('abi-check: the interface between kernel and programs changed:', file=sys.stderr)
    for line in changed:
        print('  ' + line.split()[-1], file=sys.stderr)
    print('Raise C3_ABI_VERSION in include/c3os_abi.h if a program can depend on the change, then run\n'
          '  python3 tools/abi-check.py --update', file=sys.stderr)
    return 1


if __name__ == '__main__':
    sys.exit(main())
