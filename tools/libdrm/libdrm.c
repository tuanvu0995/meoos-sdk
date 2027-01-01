/* libdrm.so.2 of MeoOS (docs/libdrm.md): the whole of upstream's core library, unmodified, in one piece
 * (third_party/libdrm), with its way of finding devices replaced. Upstream reads /sys and /dev/dri; MeoOS has one
 * device file, /dev/gpu0, and a call that says where the device is (DRM_IOCTL_MEOOS_DEVICE, include/gpu_abi.h).
 *
 * To programs the device is a render node, as /dev/dri/renderD128 is on Linux: buffers, sharing, fences and
 * commands, but no display modes, which belong to the system's compositor. The mode calls are all here and the
 * kernel answers them as it does any call it does not know. */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#define HAVE_VISIBILITY     1
#define HAVE_SYS_SYSCTL_H   0
#define HAVE_OPEN_MEMSTREAM 1
#define HAVE_SECURE_GETENV  1
#define MAJOR_IN_SYSMACROS  1
#define UDEV                1           /* it never makes device files itself */
#include <pthread.h>
#include "xf86drm.h"

#define DEVICE          "/dev/gpu0"
#define DEVICE_MAJOR    226
#define DEVICE_MINOR    128         /* GPU_DEV_MAJOR, GPU_DEV_MINOR of include/gpu_abi.h: Linux's first render node */

/* Upstream's own versions of what this file replaces get other names. Nothing calls them, libdrm.map exports only
 * drm*, and the linker leaves them out. */
#define drmAvailable                    unused_drmAvailable
#define drmOpen                         unused_drmOpen
#define drmOpenWithType                 unused_drmOpenWithType
#define drmOpenRender                   unused_drmOpenRender
#define drmGetNodeTypeFromFd            unused_drmGetNodeTypeFromFd
#define drmGetNodeTypeFromDevId         unused_drmGetNodeTypeFromDevId
#define drmGetDeviceNameFromFd          unused_drmGetDeviceNameFromFd
#define drmGetDeviceNameFromFd2         unused_drmGetDeviceNameFromFd2
#define drmGetPrimaryDeviceNameFromFd   unused_drmGetPrimaryDeviceNameFromFd
#define drmGetRenderDeviceNameFromFd    unused_drmGetRenderDeviceNameFromFd
#define drmGetDevice                    unused_drmGetDevice
#define drmGetDevice2                   unused_drmGetDevice2
#define drmGetDeviceFromDevId           unused_drmGetDeviceFromDevId
#define drmGetDevices                   unused_drmGetDevices
#define drmGetDevices2                  unused_drmGetDevices2
int drmOpenWithType(const char *name, const char *busid, int type);
#include "xf86drm.c"
#undef drmAvailable
#undef drmOpen
#undef drmOpenWithType
#undef drmOpenRender
#undef drmGetNodeTypeFromFd
#undef drmGetNodeTypeFromDevId
#undef drmGetDeviceNameFromFd
#undef drmGetDeviceNameFromFd2
#undef drmGetPrimaryDeviceNameFromFd
#undef drmGetRenderDeviceNameFromFd
#undef drmGetDevice
#undef drmGetDevice2
#undef drmGetDeviceFromDevId
#undef drmGetDevices
#undef drmGetDevices2
#undef memclear                     /* xf86drmMode.c has the same one */
#include "xf86drmHash.c"
#include "xf86drmMode.c"
#include "xf86drmRandom.c"
#undef SL_MAIN
#include "xf86drmSL.c"

/* DRM_IOCTL_MEOOS_DEVICE of include/gpu_abi.h, whose other names are those of drm.h. */
struct drm_meoos_device {
    uint16_t bustype, domain;
    uint8_t bus, dev, func, revision;
    uint16_t vendor, device, subvendor, subdevice;
};
#define DRM_IOCTL_MEOOS_DEVICE  DRM_IOR(0xff, struct drm_meoos_device)
#define DRM_MEOOS_BUS_PCI       1
_Static_assert(DRM_IOCTL_MEOOS_DEVICE == 0x801064ff, "the kernel's number of it");

/* ---- where the one device is ---- */

static pthread_mutex_t where_lock = PTHREAD_MUTEX_INITIALIZER;
static struct drm_meoos_device where;
static bool where_known;            /* it never changes, so a process asks once */

static bool is_device(dev_t id) { return id == makedev(DEVICE_MAJOR, DEVICE_MINOR); }

/* 0, or -errno. 'fd': the open device, or -1 to open it for the question: a process that may not use the GPU then
 * sees none, and one that only lists the devices does not keep it open. */
static int ask(int fd, struct drm_meoos_device *out)
{
    int r = 0;
    pthread_mutex_lock(&where_lock);
    if (!where_known) {
        int own = fd < 0 ? open(DEVICE, O_RDWR | O_CLOEXEC) : -1;
        if (fd < 0 && own < 0) r = -errno;
        else if (drmIoctl(fd < 0 ? own : fd, DRM_IOCTL_MEOOS_DEVICE, &where)) r = -errno;
        else where_known = true;
        if (own >= 0) close(own);
    }
    *out = where;
    pthread_mutex_unlock(&where_lock);
    return r;
}

/* Everything in one allocation, which the caller gives back with drmFreeDevice() */
struct device {
    drmDevice base;                 /* first */
    char *nodes[DRM_NODE_MAX];
    char name[DRM_NODE_MAX][sizeof(DEVICE)];
    union { drmPciBusInfo pci; drmPlatformBusInfo platform; } bus;
    union { drmPciDeviceInfo pci; drmPlatformDeviceInfo platform; } info;
};

static int get_device(int fd, uint32_t flags, drmDevicePtr *out)
{
    struct drm_meoos_device w;
    if (drm_device_validate_flags(flags)) return -EINVAL;
    int r = ask(fd, &w);
    if (r || !out) return r;
    struct device *d = calloc(1, sizeof(*d));
    if (!d) return -ENOMEM;
    for (int i = 0; i < DRM_NODE_MAX; i++) d->nodes[i] = d->name[i];
    strcpy(d->name[DRM_NODE_RENDER], DEVICE);
    d->base.nodes = d->nodes;
    d->base.available_nodes = 1 << DRM_NODE_RENDER;
    if (w.bustype == DRM_MEOOS_BUS_PCI) {
        d->base.bustype = DRM_BUS_PCI;
        d->bus.pci = (drmPciBusInfo){ .domain = w.domain, .bus = w.bus, .dev = w.dev, .func = w.func };
        d->info.pci = (drmPciDeviceInfo){ .vendor_id = w.vendor, .device_id = w.device, .subvendor_id = w.subvendor,
                                          .subdevice_id = w.subdevice, .revision_id = w.revision };
        d->base.businfo.pci = &d->bus.pci;
        d->base.deviceinfo.pci = &d->info.pci;
    } else {
        d->base.bustype = DRM_BUS_PLATFORM;
        strcpy(d->bus.platform.fullname, "/gpu0");
        d->base.businfo.platform = &d->bus.platform;
        d->base.deviceinfo.platform = &d->info.platform;
        d->info.platform.compatible = calloc(1, sizeof(char *));       /* an empty list; drmFreeDevice() frees it */
        if (!d->info.platform.compatible) { free(d); return -ENOMEM; }
    }
    *out = &d->base;
    return 0;
}

drm_public int drmGetDeviceFromDevId(dev_t id, uint32_t flags, drmDevicePtr *device)
{
    if (!device || !is_device(id)) return -EINVAL;
    return get_device(-1, flags, device);
}

drm_public int drmGetDevice2(int fd, uint32_t flags, drmDevicePtr *device)
{
    struct stat st;
    if (fd == -1 || !device) return -EINVAL;
    if (fstat(fd, &st)) return -errno;
    if (!S_ISCHR(st.st_mode) || !is_device(st.st_rdev)) return -EINVAL;
    return get_device(fd, flags, device);
}

drm_public int drmGetDevice(int fd, drmDevicePtr *device)
{
    return drmGetDevice2(fd, DRM_DEVICE_GET_PCI_REVISION, device);
}

/* No device, or none this process may use: an empty list, no error */
drm_public int drmGetDevices2(uint32_t flags, drmDevicePtr devices[], int max_devices)
{
    if (drm_device_validate_flags(flags)) return -EINVAL;
    if (devices && max_devices < 1) return 0;
    int r = get_device(-1, flags, devices);
    return !r ? 1 : r == -ENOMEM ? r : 0;
}

drm_public int drmGetDevices(drmDevicePtr devices[], int max_devices)
{
    return drmGetDevices2(DRM_DEVICE_GET_PCI_REVISION, devices, max_devices);
}

/* ---- nodes and their names ---- */

drm_public int drmGetNodeTypeFromDevId(dev_t id) { return is_device(id) ? DRM_NODE_RENDER : -EINVAL; }

drm_public int drmGetNodeTypeFromFd(int fd)
{
    struct stat st;
    if (fstat(fd, &st)) return -1;
    if (S_ISCHR(st.st_mode) && is_device(st.st_rdev)) return DRM_NODE_RENDER;
    errno = EINVAL;
    return -1;
}

drm_public char *drmGetDeviceNameFromFd2(int fd)
{
    return drmGetNodeTypeFromFd(fd) == DRM_NODE_RENDER ? strdup(DEVICE) : NULL;
}

drm_public char *drmGetDeviceNameFromFd(int fd) { return drmGetDeviceNameFromFd2(fd); }
drm_public char *drmGetRenderDeviceNameFromFd(int fd) { return drmGetDeviceNameFromFd2(fd); }

drm_public char *drmGetPrimaryDeviceNameFromFd(int fd)
{
    errno = ENODEV;                 /* there is no node that sets display modes */
    return NULL;
}

/* ---- opening it ---- */

drm_public int drmOpenRender(int minor)
{
    if (minor == DEVICE_MINOR) return open(DEVICE, O_RDWR | O_CLOEXEC);
    errno = ENOENT;
    return -1;
}

/* By the name of its driver ("i915", "virtio_gpu"). There are no bus ids to open by, and no primary node. */
drm_public int drmOpenWithType(const char *name, const char *busid, int type)
{
    int fd = name && type == DRM_NODE_RENDER ? drmOpenRender(DEVICE_MINOR) : -1;
    if (fd >= 0) {
        drmVersionPtr v = drmGetVersion(fd);
        bool same = v && !strcmp(v->name, name);
        drmFreeVersion(v);
        if (same) return fd;
        close(fd);
    }
    errno = ENODEV;
    return -1;
}

drm_public int drmOpen(const char *name, const char *busid) { return drmOpenWithType(name, busid, DRM_NODE_PRIMARY); }

drm_public int drmAvailable(void)
{
    struct drm_meoos_device w;
    return !ask(-1, &w);
}
