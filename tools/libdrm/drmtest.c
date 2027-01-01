/* A test of libdrm on MeoOS (docs/libdrm.md): what Mesa's loader, EGL, GBM and WebKit ask it, and the calls of a frame.
 * Needs a GPU driver with buffers that can be shared: a virtio-gpu with Venus, or the fake GPU of
 * tests/kmod/fakegpu/share.c. Prints "drmtest: passed" or "drmtest: N FAILED". */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <unistd.h>
#include "xf86drm.h"
#include "xf86drmMode.h"
#include "drm_fourcc.h"
#include "libsync.h"

/* The manifest (docs/sandbox-design.md): the program asks for the GPU */
__attribute__((section(".note.c3os"), used, aligned(4)))
static const struct { uint32_t namesz, descsz, type; char name[8]; uint16_t version, size; uint32_t request, flags, zero; }
note = { 5, 16, 1, "c3os", 1, 16, 1u << 20 /* SBX_GPU */, 0, 0 };

static int failed;
static void check(int ok, const char *what)
{
    failed += !ok;
    printf("drmtest %s: %s\n", ok ? "ok  " : "FAIL", what);
}

/* A buffer of one or more pages that programs can map: the one thing that is the driver's. 0: none */
static uint32_t buffer(int fd, const char *driver, uint64_t *map_at)
{
    if (!strcmp(driver, "fakegpu")) {
        struct { uint32_t handle, pages; uint64_t offset; } a = { .pages = 4 };
        if (drmIoctl(fd, DRM_IOWR(0x40, a), &a)) return 0;
        *map_at = a.offset;
        return a.handle;
    }
    struct { uint64_t param, value; } want = { 1, 4 };                      /* the capset: Venus */
    struct { uint32_t num, pad; uint64_t params; } init = { 1, 0, (uintptr_t)&want };
    struct {
        uint32_t mem, flags, handle, res; uint64_t size; uint32_t pad, cmd_size; uint64_t cmd, id;
    } blob = { .mem = 2 /* HOST3D */, .flags = 1 /* mappable, all virglrenderer takes here */, .size = 16384 };
    struct { uint64_t offset; uint32_t handle, pad; } map;
    if (drmIoctl(fd, DRM_IOWR(0x4b, init), &init) || drmIoctl(fd, DRM_IOWR(0x4a, blob), &blob)) return 0;
    map.handle = blob.handle;
    map.pad = 0;
    if (drmIoctl(fd, DRM_IOWR(0x41, map), &map)) return 0;
    *map_at = map.offset;
    return blob.handle;
}

static void discovery(int fd)
{
    struct stat st;
    check(!fstat(fd, &st) && S_ISCHR(st.st_mode) && major(st.st_rdev) == 226 && minor(st.st_rdev) == 128,
          "the device file has the numbers of a render node");
    struct stat by_name;
    check(!stat("/dev/gpu0", &by_name) && by_name.st_rdev == st.st_rdev, "by its name too");
    check(!stat("/dev/null", &by_name) && by_name.st_rdev == makedev(1, 3), "/dev/null is 1:3");
    check(drmGetNodeTypeFromFd(fd) == DRM_NODE_RENDER, "drmGetNodeTypeFromFd");
    char *name = drmGetRenderDeviceNameFromFd(fd), *name2 = drmGetDeviceNameFromFd2(fd);
    check(name && !strcmp(name, "/dev/gpu0") && name2 && !strcmp(name, name2), "its name");
    free(name);
    free(name2);
    check(!drmGetPrimaryDeviceNameFromFd(fd), "no primary node");
    int null = open("/dev/null", O_RDWR);
    check(drmGetNodeTypeFromFd(null) == -1 && errno == EINVAL, "/dev/null is no GPU");

    drmDevicePtr one = NULL, other = NULL, list[4] = { 0 };
    check(drmGetDevice2(null, 0, &one) == -EINVAL, "drmGetDevice2 refuses it");
    close(null);
    check(!drmGetDevice2(fd, 0, &one) && one && one->available_nodes == 1 << DRM_NODE_RENDER &&
          !strcmp(one->nodes[DRM_NODE_RENDER], "/dev/gpu0"), "drmGetDevice2");
    if (!one) return;
    printf("drmtest: bus %d", one->bustype);
    if (one->bustype == DRM_BUS_PCI)
        printf(", %04x:%02x:%02x.%u, %04x:%04x revision %u", one->businfo.pci->domain, one->businfo.pci->bus,
               one->businfo.pci->dev, one->businfo.pci->func, one->deviceinfo.pci->vendor_id,
               one->deviceinfo.pci->device_id, one->deviceinfo.pci->revision_id);
    puts("");
    check(drmGetDevices2(0, NULL, 0) == 1 && drmGetDevices2(0, list, 4) == 1, "drmGetDevices2: one");
    check(list[0] && drmDevicesEqual(one, list[0]), "drmDevicesEqual: the same");
    check(!drmGetDeviceFromDevId(st.st_rdev, 0, &other) && drmDevicesEqual(one, other), "drmGetDeviceFromDevId");
    drmFreeDevice(&one);
    drmFreeDevice(&other);
    drmFreeDevices(list, 1);
    int again = drmOpenRender(128);
    check(again >= 0, "drmOpenRender");
    close(again);
}

static void as_a_render_node(int fd)
{
    uint64_t value = 0;
    check(!drmGetCap(fd, DRM_CAP_TIMESTAMP_MONOTONIC, &value) && value == 1, "DRM_CAP_TIMESTAMP_MONOTONIC");
    check(!drmIsMaster(fd) && drmSetMaster(fd), "never the display's master");
    check(!drmModeGetResources(fd) && errno == EACCES, "no display modes: EACCES");
    check(!drmIsKMS(fd), "drmIsKMS");
    char *format = drmGetFormatName(DRM_FORMAT_XRGB8888), *linear = drmGetFormatModifierName(DRM_FORMAT_MOD_LINEAR);
    check(format && !strcmp(format, "XR24") && linear && !strcmp(linear, "LINEAR"), "names of formats");
    free(format);
    free(linear);
}

static void share(int fd, uint32_t handle, uint64_t map_at)
{
    int buf = -1, mine;
    uint32_t back = 0;
    check(!drmPrimeHandleToFD(fd, handle, DRM_CLOEXEC | DRM_RDWR, &buf) && buf >= 0, "drmPrimeHandleToFD");
    check(!drmPrimeFDToHandle(fd, buf, &back) && back == handle, "drmPrimeFDToHandle: the handle it has");
    check(lseek(buf, 0, SEEK_END) == 16384, "the size of the buffer, as Mesa asks it");
    uint32_t *a = mmap(NULL, 16384, PROT_READ | PROT_WRITE, MAP_SHARED, fd, (off_t)map_at);
    uint32_t *b = mmap(NULL, 16384, PROT_READ | PROT_WRITE, MAP_SHARED, buf, 0);
    check(a != MAP_FAILED && b != MAP_FAILED, "mapped through the device and through the descriptor");
    struct { uint64_t flags; } begin = { 3 }, end = { 3 | 4 };              /* DMA_BUF_SYNC_RW, _END */
    check(!drmIoctl(buf, _IOW('b', 0, begin), &begin), "DMA_BUF_IOCTL_SYNC");
    if (a != MAP_FAILED && b != MAP_FAILED) {
        a[1000] = 0x12345678;
        check(b[1000] == 0x12345678, "it is the same memory");
        munmap(a, 16384);
        munmap(b, 16384);
    }
    check(!drmIoctl(buf, _IOW('b', 0, end), &end), "and its end");
    struct { uint32_t flags; int32_t fd; } sync = { 1, -1 };                /* DMA_BUF_SYNC_READ */
    check(!drmIoctl(buf, _IOWR('b', 2, sync), &sync) && !sync_wait(sync.fd, 1000), "its fences as a sync file");
    mine = sync_merge("both", sync.fd, sync.fd);
    check(mine >= 0 || errno == ENOTTY, "sync_merge, where the driver has syncobjs");
    if (mine >= 0) close(mine);
    close(sync.fd);
    close(buf);
    check(!drmCloseBufferHandle(fd, handle) && drmCloseBufferHandle(fd, handle), "drmCloseBufferHandle, once");
}

static void syncobjs(int fd)
{
    uint64_t has = 0;
    if (drmGetCap(fd, DRM_CAP_SYNCOBJ_TIMELINE, &has) || !has) {
        puts("drmtest: this driver has no syncobjs");
        return;
    }
    uint32_t a = 0, b = 0, c = 0, first = 9, many[12];
    uint64_t two = 2, five = 5, at = 0;
    int shared = -1, file = -1;
    check(!drmSyncobjCreate(fd, 0, &a) && !drmSyncobjCreate(fd, DRM_SYNCOBJ_CREATE_SIGNALED, &b), "drmSyncobjCreate");
    check(!drmSyncobjWait(fd, &b, 1, 0, 0, &first) && !first, "a signalled one");
    check(drmSyncobjWait(fd, &a, 1, 0, 0, NULL) == -EINVAL, "one without a fence: EINVAL");
    check(drmSyncobjWait(fd, &a, 1, 0, DRM_SYNCOBJ_WAIT_FLAGS_WAIT_FOR_SUBMIT, NULL) == -ETIME, "waited for: ETIME");
    uint32_t both[2] = { a, b };
    first = 9;
    check(!drmSyncobjWait(fd, both, 2, 0, DRM_SYNCOBJ_WAIT_FLAGS_WAIT_FOR_SUBMIT, &first) && first == 1, "any of two");
    check(!drmSyncobjTimelineSignal(fd, &a, &five, 1) && !drmSyncobjQuery(fd, &a, &at, 1) && at == 5, "a timeline at 5");
    check(!drmSyncobjTimelineWait(fd, &a, &two, 1, 0, 0, NULL), "2 is reached");
    check(!drmSyncobjHandleToFD(fd, a, &shared) && !drmSyncobjFDToHandle(fd, shared, &c) && c != a, "shared");
    at = 0;
    check(!drmSyncobjQuery2(fd, &c, &at, 1, DRM_SYNCOBJ_QUERY_FLAGS_LAST_SUBMITTED) && at == 5, "the same timeline");
    check(!drmSyncobjExportSyncFile(fd, b, &file) && !sync_wait(file, 1000), "drmSyncobjExportSyncFile");
    check(!drmSyncobjReset(fd, &b, 1) && !drmSyncobjImportSyncFile(fd, b, file) &&
          !drmSyncobjWait(fd, &b, 1, 0, 0, NULL), "drmSyncobjImportSyncFile");
    check(!drmSyncobjTransfer(fd, c, 9, b, 0, 0) && !drmSyncobjQuery(fd, &a, &at, 1) && at == 9, "drmSyncobjTransfer");
    close(shared);
    close(file);
    int ok = 1;
    for (int i = 0; i < 12; i++) ok &= !drmSyncobjCreate(fd, 0, &many[i]);
    check(ok && !drmSyncobjSignal(fd, many, 12) &&
          !drmSyncobjWait(fd, many, 12, 0, DRM_SYNCOBJ_WAIT_FLAGS_WAIT_ALL, NULL), "twelve at once");
    for (int i = 0; i < 12; i++) ok &= !drmSyncobjDestroy(fd, many[i]);
    check(ok && !drmSyncobjDestroy(fd, a) && !drmSyncobjDestroy(fd, b) && !drmSyncobjDestroy(fd, c) &&
          drmSyncobjDestroy(fd, c), "drmSyncobjDestroy, once");
}

int main(void)
{
    int fd = open("/dev/gpu0", O_RDWR | O_CLOEXEC);
    if (fd < 0) { printf("drmtest: cannot open /dev/gpu0: %s\n", strerror(errno)); return 1; }
    drmVersionPtr v = drmGetVersion(fd);
    check(v && v->name_len == (int)strlen(v->name), "drmGetVersion");
    if (!v) return 1;
    printf("drmtest: driver %s %d.%d\n", v->name, v->version_major, v->version_minor);
    int named = drmOpenWithType(v->name, NULL, DRM_NODE_RENDER);
    check(named >= 0 && drmOpenWithType("another", NULL, DRM_NODE_RENDER) < 0, "drmOpenWithType");
    close(named);
    discovery(fd);
    as_a_render_node(fd);
    uint64_t map_at = 0;
    uint32_t handle = buffer(fd, v->name, &map_at);
    check(handle != 0, "a buffer");
    if (handle) share(fd, handle, map_at);
    syncobjs(fd);
    drmFreeVersion(v);
    close(fd);
    if (failed) printf("drmtest: %d FAILED\n", failed);
    else puts("drmtest: passed");
    return failed != 0;
}
