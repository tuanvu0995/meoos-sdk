/* The Open dialog of a sandboxed app (include/filepick.h) */
#include "c3os.h"
#include "c3sys.h"
#include "filepick.h"

int file_pick(int win, const struct c3_file_pick *pick) { return (int)SC3(C3_file_pick, win, pick, 0); }
int file_pick_cancel(int win, int request)              { return (int)SC3(C3_file_pick, win, 0, request); }
int file_pick_take(int win, struct c3_file_picked *out) { return (int)SC2(C3_file_pick_take, win, out); }
int file_pick_info(struct c3_file_pick_info *out)       { return (int)SC1(C3_file_pick_info, out); }
int file_pick_attach(int win)                           { return (int)SC1(C3_file_pick_attach, win); }
int file_pick_answer(int fd)                            { return (int)SC3(C3_file_pick_answer, fd, 0, 0); }
int file_pick_answer_save(const char *path, int replace){ return (int)SC3(C3_file_pick_answer, -1, path, replace); }
int file_pick_commit(int fd)                            { return (int)SC2(C3_file_pick_commit, fd, 1); }
int file_pick_discard(int fd)                           { return (int)SC2(C3_file_pick_commit, fd, 0); }
