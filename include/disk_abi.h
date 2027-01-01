/* The disk calls between the kernel and programs (docs/disks-design.md section 5). The block of numbers is
 * 0x10A4 - 0x10AF. All are for system programs. Errors are negative errno values. */
#pragma once
#include <stdint.h>

#define C3_volumes       0x10A4 /* (struct c3_volume *out, int max): the mounted volumes of other disks, for every
                                 * program; returns how many. The system volume, "/", is not among them */
#define C3_disks         0x10A5 /* (struct c3_disk *out, int max): the disks; returns how many were written */
#define C3_disk_parts    0x10A6 /* (uint32_t id, struct c3_part *out, int max): the partitions of a disk, and part 0
                                 * for a file system over the whole disk; returns how many. -ENODEV: no such disk */
#define C3_disk_mount    0x10A7 /* (uint32_t id, uint32_t part): mount the SenFS volume under /volumes.
                                 * -EINVAL: no SenFS volume there, -EBUSY: already mounted, -ENOMEM: too many */
#define C3_disk_unmount  0x10A8 /* (uint32_t id, uint32_t part): eject. -EBUSY: a file or folder of it is in use */
#define C3_disk_erase    0x10A9 /* (uint32_t id, uint32_t change, const char *label): start erasing a disk into one
                                 * SenFS volume, for the Disks app. Needs the consent "disk-erase", for an internal
                                 * disk "disk-erase-internal", target "d<id>.<change>"; the kernel then asks at
                                 * the machine. -ESTALE: the disk changed, -EPERM: it cannot be written or a volume
                                 * of it is mounted, -EACCES: not approved */
#define C3_disk_check    0x10AA /* (int op, const char *at, struct c3_disk_check *out): check the volume mounted at
                                 * 'at' ("/" or a mount point). op C3_CHECK_*; 'at' is used by C3_CHECK_START only,
                                 * 'out' by C3_CHECK_STATE only. -ENOENT: no such volume, or nothing was checked
                                 * yet; -EBUSY: a check runs; -ENOTSUP: the file system cannot be checked */
#define C3_disk_install  0x10AD /* (int op, uint32_t id, uint32_t change, void *out): the installer only.
                                * op C3_INSTALL_CHECK fills a struct c3_install, C3_INSTALL_REPORT a struct
                                * c3_disk_report; C3_INSTALL_START erases the disk and installs, after the consent
                                * "disk-install" and Y on the machine's keyboard; follow with C3_disk_job.
                                * -ENOENT: the system carries no image to install, -EBADMSG: its signature or
                                * hash is wrong */
#define C3_INSTALL_CHECK 0
#define C3_INSTALL_START 1
#define C3_INSTALL_RESTART 2       /* restart the machine; only after an installation that ended without an error */
#define C3_INSTALL_REPORT 3
/* As C3_INSTALL_START for a disk whose report has REPORT_KEEP: the system is written anew and the data partition
 * is left as it is. The consent's target ends in "k". */
#define C3_INSTALL_KEEP 4
struct c3_install {
    uint32_t refused;               /* DISK_NO_* of include/disks.h; 0: it may be installed onto */
    uint32_t change;
    uint64_t min_bytes;             /* the smallest disk the installer takes */
};
_Static_assert(sizeof(struct c3_install) == 16, "rust/meokit/src/disks.rs has a copy");

#define C3_REPORT_ROWS  12
#define C3_REPORT_WIDTH 64
/* As struct disk_report of include/diskreport.h: what is on a disk and the worst that erasing it does */
struct c3_report_row {
    uint8_t icon;                   /* REPORT_ICON_* */
    char    label[35];
    char    size[12];
};
struct c3_disk_report {
    uint32_t flags, nrows;          /* REPORT_* */
    char     warn[2][C3_REPORT_WIDTH];  /* an empty line ends them */
    struct c3_report_row row[C3_REPORT_ROWS];
};
_Static_assert(sizeof(struct c3_disk_report) == 712, "rust/meokit/src/disks.rs has a copy");
#define C3_disk_job      0x10AB /* (struct c3_disk_job *out): the running or last erase. -ENOENT: none yet */

enum { C3_BUS_VIRTIO, C3_BUS_USB, C3_BUS_NVME, C3_BUS_SATA };

#define C3_DISK_SYSTEM      1u
#define C3_DISK_EXTERNAL    2u
#define C3_DISK_READONLY    4u  /* the device takes no writes */
#define C3_DISK_EJECTED     8u  /* external, its last volume ejected and none mounted since: it is still plugged in,
                                 * but not to be offered as a drive. Plugged in again it is a new disk */

enum { C3_TABLE_GPT, C3_TABLE_NONE, C3_TABLE_MBR, C3_TABLE_DAMAGED, C3_TABLE_UNSUPPORTED, C3_TABLE_UNREADABLE };

/* Why the Disks app cannot erase a disk. C3_LOCK_SAFETY is no longer given: it keeps the numbers after it. */
enum { C3_LOCK_NONE, C3_LOCK_SYSTEM, C3_LOCK_INTERNAL, C3_LOCK_SAFETY, C3_LOCK_UNREADABLE, C3_LOCK_READONLY,
       C3_LOCK_MACHINE /* writing is not enabled on a real machine yet */,
       C3_LOCK_NO_SYSTEM /* internal, and which disk the system runs from is not certain */,
       C3_LOCK_TWIN /* it carries the disk GUID the system was started from */ };

enum { C3_WARN_NONE, C3_WARN_SYSTEM /* an operating system or boot files */, C3_WARN_UNREADABLE,
       C3_WARN_UNKNOWN /* damaged or unsupported partitions */ };

enum { C3_FS_UNKNOWN, C3_FS_EMPTY_START, C3_FS_FAT, C3_FS_NTFS, C3_FS_BITLOCKER, C3_FS_EXFAT, C3_FS_EXT,
       C3_FS_LUKS, C3_FS_XFS, C3_FS_BTRFS, C3_FS_RAID, C3_FS_REFS, C3_FS_SENFS };

struct c3_disk {
    uint32_t id, change;
    uint32_t sector_size, flags;    /* C3_DISK_* */
    uint64_t size;                  /* bytes */
    uint8_t  table;                 /* C3_TABLE_*; C3_TABLE_NONE does not mean blank */
    uint8_t  nparts;
    uint8_t  lock;                  /* C3_LOCK_* */
    uint8_t  warning;               /* C3_WARN_*: what an erase would destroy, also while it is not locked */
    uint8_t  bus;                   /* C3_BUS_* */
    uint8_t  reserved[3];
    char     serial_tail[4];        /* the last four characters of the serial, zero filled */
    char     name[8];               /* "disk0" */
    char     model[48];
};
_Static_assert(sizeof(struct c3_disk) == 96, "rust/meokit/src/disks.rs has a copy");

#define C3_PART_MOUNTED       1u
#define C3_PART_WINDOWS       2u    /* Windows' boot files (EFI system partition) or a Windows installation (NTFS) */

struct c3_part {
    uint32_t part;                  /* the slot of the table, from 1; 0: the whole disk */
    uint8_t  fs;                    /* C3_FS_* */
    uint8_t  flags;                 /* C3_PART_* */
    uint16_t reserved;
    uint64_t start, size;           /* bytes */
    uint8_t  type[16];              /* GPT type GUID, zero without a GPT */
    char     name[48];              /* GPT name, UTF-8, cut at a character */
    char     at[48];                /* where it is mounted, else empty */
};
_Static_assert(sizeof(struct c3_part) == 136, "rust/meokit/src/disks.rs has a copy");

enum { C3_ERASE_CLEAR = 1, C3_ERASE_TABLE, C3_ERASE_FORMAT, C3_ERASE_VERIFY };

struct c3_disk_job {
    uint32_t disk;
    uint8_t  running, phase;        /* phase: C3_ERASE_*, the one that runs or failed */
    uint16_t reserved;
    int32_t  error;                 /* 0 or a negative errno, once it stopped running */
    uint32_t wrote;                 /* 1: something of the disk was written */
};
_Static_assert(sizeof(struct c3_disk_job) == 16, "rust/meokit/src/disks.rs has a copy");

#define C3_VOLUME_READONLY 1u

struct c3_volume {
    uint32_t disk, part;            /* as in C3_disk_mount */
    uint32_t flags;                 /* C3_VOLUME_* */
    uint32_t reserved;
    char     at[48];                /* mount point */
};
_Static_assert(sizeof(struct c3_volume) == 64, "rust/meokit/src/disks.rs has a copy");

enum { C3_CHECK_START, C3_CHECK_STATE, C3_CHECK_CANCEL };
enum { C3_CHECK_RUNNING = 1, C3_CHECK_DONE, C3_CHECK_CANCELLED, C3_CHECK_FAILED };

struct c3_disk_check {
    uint8_t  state;                 /* C3_CHECK_RUNNING... */
    uint8_t  reserved[3];
    int32_t  error;                 /* C3_CHECK_FAILED: a negative errno */
    uint64_t nodes, blocks;         /* tree nodes and data blocks verified so far */
    uint64_t bad_nodes, bad_blocks; /* damage found; nothing is repaired */
    char     at[48];                /* the volume */
};
_Static_assert(sizeof(struct c3_disk_check) == 88, "rust/meokit/src/disks.rs has a copy");

int c3_volumes(struct c3_volume *out, int max);
int c3_disks(struct c3_disk *out, int max);                     /* user/lib/disks.c */
int c3_disk_parts(uint32_t id, struct c3_part *out, int max);
int c3_disk_mount(uint32_t id, uint32_t part);
int c3_disk_unmount(uint32_t id, uint32_t part);
int c3_disk_erase(uint32_t id, uint32_t change, const char *label);
int c3_disk_install(int op, uint32_t id, uint32_t change, void *out);
int c3_disk_job(struct c3_disk_job *out);
int c3_disk_check(int op, const char *at, struct c3_disk_check *out);
