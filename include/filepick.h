/* filepick.h - the Open and Save dialogs for a sandboxed app (docs/sandbox-design.md, "A file the user picks"). The
 * app asks, the system's file chooser asks the user, and the app gets a descriptor and a base name, never a path: the
 * chosen file read-only, or for Save a new file beside the chosen name that takes its place only on commit. The
 * display server holds the request (gui/filepick.c). */
#pragma once
#include <stddef.h>
#include <stdint.h>
#include "c3os_syscall.h"

#define C3_FILE_PICK_ENDINGS 64     /* bytes of the list of endings, with the final 0 */
#define C3_FILE_PICK_NAME    256    /* bytes of a base name, with the final 0 */
#define C3_FILE_PICK_APP     32     /* bytes of an app's name, with the final 0 */

enum { C3_PICK_ALL = 0, C3_PICK_TEXT, C3_PICK_PICTURES, C3_PICK_SAVE };

struct c3_file_pick {
    uint32_t size;                          /* sizeof(struct c3_file_pick) */
    uint32_t kind;                          /* C3_PICK_*: what the dialog lists first; "All files" stays offered */
    char     endings[C3_FILE_PICK_ENDINGS]; /* or "" : endings without dots, "srt,vtt" (then kind is C3_PICK_ALL) */
    char     name[C3_FILE_PICK_NAME];       /* C3_PICK_SAVE: the name suggested (see file_pick); else "" */
};

struct c3_file_picked {
    uint32_t size;                          /* sizeof(struct c3_file_picked) */
    int32_t  fd;                            /* closed on exec; read-only, for C3_PICK_SAVE read and write */
    char     name[C3_FILE_PICK_NAME];       /* the base name */
};

/* What the chooser is told about the request it was started for */
struct c3_file_pick_info {
    uint32_t size, kind;
    char     endings[C3_FILE_PICK_ENDINGS];
    char     app[C3_FILE_PICK_APP];         /* the asking app's name, from the system */
    char     name[C3_FILE_PICK_NAME];       /* C3_PICK_SAVE: the suggested name */
};

/* For apps. file_pick: ask the user for a file, over the caller's window `win`, which needs the focus, a real click
 * or key press that nothing has used yet, and must not be a dialog of another window. The number of the request
 * (above 0), or -errno. The answer is the event WIN_EV_FILE_PICKED on `win` with that number in `key` (button 1:
 * fetch it with file_pick_take; 0: cancelled). file_pick_cancel takes back that request, and no newer one.
 * A suggested name is UTF-8 of at most 128 bytes without "/", "..", a leading dot, control, invisible or text
 * direction characters, or two spaces in a row, or the answer is -EINVAL; the user may type any name. */
int file_pick(int win, const struct c3_file_pick *pick);
int file_pick_cancel(int win, int request);
int file_pick_take(int win, struct c3_file_picked *out);
/* C3_PICK_SAVE: what file_pick_take() gave is an empty new file that only its owner can read. Write it, then commit:
 * it is synced, gets the mode of the file it replaces (a new one: 0644) and takes the chosen name in one step, and
 * the descriptor is closed. A commit with nothing written leaves an empty file; do not commit after a write that
 * failed. -EEXIST: a file has appeared there that the user was not asked about. A failed commit leaves the save as
 * it was, except when only the sync of the new name failed: the file has the name then and the descriptor is
 * closed. So after any failed commit end with file_pick_discard (-EBADF: closed already), not with close().
 * file_pick_discard removes the new file instead, as close() of the last descriptor and the end of the process do.
 * Until one of these the old file is untouched. A commit seals nothing: a duplicate of the descriptor, one a helper
 * holds and a writable shared mapping made before it still change the saved file. */
int file_pick_commit(int fd);
int file_pick_discard(int fd);

/* For the chooser the system started, and nobody else. -EAGAIN: not known yet, ask again. */
int file_pick_info(struct c3_file_pick_info *out);
int file_pick_attach(int win);      /* make `win` a trusted window over the asking one */
int file_pick_answer(int fd);       /* a read-only descriptor of the chosen file; -1: cancelled */
/* C3_PICK_SAVE: the full path the user agreed to, reached through no link; replace: they were asked about a file
 * that is there */
int file_pick_answer_save(const char *path, int replace);
