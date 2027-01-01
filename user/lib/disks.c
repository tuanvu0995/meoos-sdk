/* The disk calls (include/disk_abi.h) for system programs. */
#include "c3os.h"
#include "c3sys.h"
#include "disk_abi.h"

int c3_volumes(struct c3_volume *out, int max) { return (int)SC2(C3_volumes, out, max); }
int c3_disks(struct c3_disk *out, int max) { return (int)SC2(C3_disks, out, max); }
int c3_disk_parts(uint32_t id, struct c3_part *out, int max) { return (int)SC3(C3_disk_parts, id, out, max); }
int c3_disk_mount(uint32_t id, uint32_t part) { return (int)SC2(C3_disk_mount, id, part); }
int c3_disk_unmount(uint32_t id, uint32_t part) { return (int)SC2(C3_disk_unmount, id, part); }
int c3_disk_erase(uint32_t id, uint32_t change, const char *label) { return (int)SC3(C3_disk_erase, id, change, label); }
int c3_disk_install(int op, uint32_t id, uint32_t change, void *out) { return (int)SC4(C3_disk_install, op, id, change, out); }
int c3_disk_job(struct c3_disk_job *out) { return (int)SC1(C3_disk_job, out); }
int c3_disk_check(int op, const char *at, struct c3_disk_check *out) { return (int)SC3(C3_disk_check, op, at, out); }
