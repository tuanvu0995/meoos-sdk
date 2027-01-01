/* The version of the interface between the kernel and the system programs (docs/app-kernel-split.md). */
#pragma once

/* Raise C3_ABI_VERSION with every addition a program can depend on: a system call, a field of a structure the two
 * share, the shared page. Raise C3_ABI_OLDEST only when an older program would no longer work. tools/abi-check.py
 * fails when a header of the interface changes and tools/abi.lock was not renewed. */
#define C3_ABI_VERSION 23u      /* the newest interface this tree has */
#define C3_ABI_OLDEST  17u      /* the oldest one the kernel still serves */
