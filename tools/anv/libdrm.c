/* A replacement for libdrm.so.2 on SenOS, for Mesa's Intel Vulkan driver (ANV), as tools/venus/libdrm.c is for
 * Venus (SenOS's docs/intel-render-design.md, "Device discovery"). The real library finds devices through /sys, which
 * SenOS does not have. This one knows the one device, /dev/gpu0, asks the kernel which Intel GPU it is and
 * passes the syncobj and PRIME calls on. The display calls that Mesa links against answer that they are not
 * there. Never run yet. */
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include <i915_drm.h>
#include <xf86drm.h>

#define DEVICE          "/dev/gpu0"
#define INTEL_VENDOR    0x8086

int drmIoctl(int fd, unsigned long request, void *arg)
{
    int r;
    do r = ioctl(fd, request, arg);
    while (r == -1 && (errno == EINTR || errno == EAGAIN));
    return r;
}

drmVersionPtr drmGetVersion(int fd)
{
    char name[32] = { 0 };
    struct drm_version v = { .name_len = sizeof(name) - 1, .name = name };
    if (drmIoctl(fd, DRM_IOCTL_VERSION, &v)) return NULL;
    drmVersionPtr out = calloc(1, sizeof(*out));
    if (!out) return NULL;
    out->version_major = v.version_major;
    out->version_minor = v.version_minor;
    out->version_patchlevel = v.version_patchlevel;
    out->name = strdup(name);
    out->name_len = (int)strlen(name);
    out->date = strdup("");
    out->desc = strdup("");
    return out;
}

void drmFreeVersion(drmVersionPtr v)
{
    if (!v) return;
    free(v->name);
    free(v->date);
    free(v->desc);
    free(v);
}

int drmGetCap(int fd, uint64_t capability, uint64_t *value)
{
    struct drm_get_cap c = { .capability = capability };
    int r = drmIoctl(fd, DRM_IOCTL_GET_CAP, &c);
    if (!r) *value = c.value;
    return r;
}

/* ---- the device ---- */

static int getparam(int fd, int param, int *value)
{
    struct drm_i915_getparam g = { .param = param, .value = value };
    return drmIoctl(fd, DRM_IOCTL_I915_GETPARAM, &g);
}

struct device {
    drmDevice base;                             /* first: the caller frees this pointer */
    char *nodes[DRM_NODE_MAX];
    drmPciBusInfo bus;
    drmPciDeviceInfo info;
};

/* The one GPU: an integrated Intel GPU is always at 0000:00:02.0; its ids are the kernel's. NULL with errno if
 * the file is not an i915 device or does not say what it is. */
static drmDevicePtr device(int fd)
{
    static char none[] = "", render[] = DEVICE;
    int id = 0, revision = 0;
    if (getparam(fd, I915_PARAM_CHIPSET_ID, &id) || getparam(fd, I915_PARAM_REVISION, &revision)) return NULL;
    struct device *d = calloc(1, sizeof(*d));
    if (!d) return NULL;
    d->nodes[DRM_NODE_PRIMARY] = d->nodes[DRM_NODE_CONTROL] = none;
    d->nodes[DRM_NODE_RENDER] = render;
    d->bus = (drmPciBusInfo){ .dev = 2 };
    d->info = (drmPciDeviceInfo){ .vendor_id = INTEL_VENDOR, .device_id = (uint16_t)id,
                                  .revision_id = (uint8_t)revision };
    d->base = (drmDevice){ .nodes = d->nodes, .available_nodes = 1 << DRM_NODE_RENDER, .bustype = DRM_BUS_PCI,
                           .businfo.pci = &d->bus, .deviceinfo.pci = &d->info };
    return &d->base;
}

int drmGetDevice2(int fd, uint32_t flags, drmDevicePtr *out)
{
    *out = device(fd);
    return *out ? 0 : -errno;
}

int drmGetDevices2(uint32_t flags, drmDevicePtr devices[], int max)
{
    int fd = open(DEVICE, O_RDWR | O_CLOEXEC);
    if (fd < 0) return 0;
    drmDevicePtr d = device(fd);
    close(fd);
    if (d && devices && max > 0) devices[0] = d;
    else drmFreeDevice(&d);
    return d || (devices == NULL) ? 1 : 0;
}

void drmFreeDevice(drmDevicePtr *d)
{
    if (!d) return;
    free(*d);
    *d = NULL;
}

void drmFreeDevices(drmDevicePtr devices[], int count)
{
    for (int i = 0; i < count; i++) drmFreeDevice(&devices[i]);
}

/* ---- syncobjs and PRIME: the return values of the real libdrm ---- */

int drmSyncobjCreate(int fd, uint32_t flags, uint32_t *handle)
{
    struct drm_syncobj_create a = { .flags = flags };
    int r = drmIoctl(fd, DRM_IOCTL_SYNCOBJ_CREATE, &a);
    if (!r) *handle = a.handle;
    return r;
}

int drmSyncobjDestroy(int fd, uint32_t handle)
{
    struct drm_syncobj_destroy a = { .handle = handle };
    return drmIoctl(fd, DRM_IOCTL_SYNCOBJ_DESTROY, &a);
}

static int syncobj_to_fd(int fd, uint32_t handle, uint32_t flags, int *out)
{
    struct drm_syncobj_handle a = { .handle = handle, .flags = flags, .fd = -1 };
    int r = drmIoctl(fd, DRM_IOCTL_SYNCOBJ_HANDLE_TO_FD, &a);
    if (!r) *out = a.fd;
    return r;
}

int drmSyncobjHandleToFD(int fd, uint32_t handle, int *obj_fd) { return syncobj_to_fd(fd, handle, 0, obj_fd); }

int drmSyncobjExportSyncFile(int fd, uint32_t handle, int *sync_file_fd)
{
    return syncobj_to_fd(fd, handle, DRM_SYNCOBJ_HANDLE_TO_FD_FLAGS_EXPORT_SYNC_FILE, sync_file_fd);
}

int drmSyncobjFDToHandle(int fd, int obj_fd, uint32_t *handle)
{
    struct drm_syncobj_handle a = { .fd = obj_fd };
    int r = drmIoctl(fd, DRM_IOCTL_SYNCOBJ_FD_TO_HANDLE, &a);
    if (!r) *handle = a.handle;
    return r;
}

int drmSyncobjImportSyncFile(int fd, uint32_t handle, int sync_file_fd)
{
    struct drm_syncobj_handle a = { .handle = handle, .fd = sync_file_fd,
                                    .flags = DRM_SYNCOBJ_FD_TO_HANDLE_FLAGS_IMPORT_SYNC_FILE };
    return drmIoctl(fd, DRM_IOCTL_SYNCOBJ_FD_TO_HANDLE, &a);
}

int drmSyncobjWait(int fd, uint32_t *handles, unsigned count, int64_t timeout_nsec, unsigned flags,
                   uint32_t *first_signaled)
{
    struct drm_syncobj_wait a = { .handles = (uintptr_t)handles, .timeout_nsec = timeout_nsec,
                                  .count_handles = count, .flags = flags };
    if (drmIoctl(fd, DRM_IOCTL_SYNCOBJ_WAIT, &a)) return -errno;
    if (first_signaled) *first_signaled = a.first_signaled;
    return 0;
}

int drmSyncobjTimelineWait(int fd, uint32_t *handles, uint64_t *points, unsigned count, int64_t timeout_nsec,
                           unsigned flags, uint32_t *first_signaled)
{
    struct drm_syncobj_timeline_wait a = { .handles = (uintptr_t)handles, .points = (uintptr_t)points,
                                           .timeout_nsec = timeout_nsec, .count_handles = count, .flags = flags };
    if (drmIoctl(fd, DRM_IOCTL_SYNCOBJ_TIMELINE_WAIT, &a)) return -errno;
    if (first_signaled) *first_signaled = a.first_signaled;
    return 0;
}

static int syncobj_array(int fd, unsigned long request, const uint32_t *handles, uint32_t count)
{
    struct drm_syncobj_array a = { .handles = (uintptr_t)handles, .count_handles = count };
    return drmIoctl(fd, request, &a);
}

int drmSyncobjReset(int fd, const uint32_t *handles, uint32_t count)
{
    return syncobj_array(fd, DRM_IOCTL_SYNCOBJ_RESET, handles, count);
}

int drmSyncobjSignal(int fd, const uint32_t *handles, uint32_t count)
{
    return syncobj_array(fd, DRM_IOCTL_SYNCOBJ_SIGNAL, handles, count);
}

static int timeline_array(int fd, unsigned long request, const uint32_t *handles, const uint64_t *points,
                          uint32_t count, uint32_t flags)
{
    struct drm_syncobj_timeline_array a = { .handles = (uintptr_t)handles, .points = (uintptr_t)points,
                                            .count_handles = count, .flags = flags };
    return drmIoctl(fd, request, &a);
}

int drmSyncobjTimelineSignal(int fd, const uint32_t *handles, uint64_t *points, uint32_t count)
{
    return timeline_array(fd, DRM_IOCTL_SYNCOBJ_TIMELINE_SIGNAL, handles, points, count, 0);
}

int drmSyncobjQuery2(int fd, uint32_t *handles, uint64_t *points, uint32_t count, uint32_t flags)
{
    return timeline_array(fd, DRM_IOCTL_SYNCOBJ_QUERY, handles, points, count, flags);
}

int drmSyncobjTransfer(int fd, uint32_t dst_handle, uint64_t dst_point, uint32_t src_handle, uint64_t src_point,
                       uint32_t flags)
{
    struct drm_syncobj_transfer a = { .src_handle = src_handle, .dst_handle = dst_handle, .src_point = src_point,
                                      .dst_point = dst_point, .flags = flags };
    return drmIoctl(fd, DRM_IOCTL_SYNCOBJ_TRANSFER, &a);
}

int drmPrimeHandleToFD(int fd, uint32_t handle, uint32_t flags, int *prime_fd)
{
    struct drm_prime_handle a = { .handle = handle, .flags = flags, .fd = -1 };
    int r = drmIoctl(fd, DRM_IOCTL_PRIME_HANDLE_TO_FD, &a);
    if (!r) *prime_fd = a.fd;
    return r;
}

int drmPrimeFDToHandle(int fd, int prime_fd, uint32_t *handle)
{
    struct drm_prime_handle a = { .fd = prime_fd };
    int r = drmIoctl(fd, DRM_IOCTL_PRIME_FD_TO_HANDLE, &a);
    if (!r) *handle = a.handle;
    return r;
}

/* ---- what Mesa links against and cannot use on this device ----
 * Defined without the headers' prototypes: a caller sees -1 (or NULL) and ENOSYS. */
#define MISSING(name)   long stub_##name(void) __asm__(#name); long stub_##name(void) { errno = ENOSYS; return -1; }
#define NOTHING(name)   void *stub_##name(void) __asm__(#name); void *stub_##name(void) { errno = ENOSYS; return NULL; }

MISSING(drmAuthMagic) MISSING(drmCrtcGetSequence) MISSING(drmCrtcQueueSequence) MISSING(drmDropMaster)
MISSING(drmHandleEvent) MISSING(drmIsMaster) MISSING(drmSetClientCap) MISSING(drmSetMaster)
MISSING(drmModeAddFB2WithModifiers) MISSING(drmModeAtomicAddProperty) MISSING(drmModeAtomicCommit)
MISSING(drmModeConnectorSetProperty) MISSING(drmModeCreatePropertyBlob) MISSING(drmModeDestroyPropertyBlob)
MISSING(drmModeRmFB)
NOTHING(drmModeAtomicAlloc) NOTHING(drmModeAtomicFree) NOTHING(drmModeFreeConnector) NOTHING(drmModeFreeCrtc)
NOTHING(drmModeFreeEncoder) NOTHING(drmModeFreeObjectProperties) NOTHING(drmModeFreePlane)
NOTHING(drmModeFreePlaneResources) NOTHING(drmModeFreeProperty) NOTHING(drmModeFreePropertyBlob)
NOTHING(drmModeFreeResources) NOTHING(drmModeGetConnector) NOTHING(drmModeGetConnectorCurrent)
NOTHING(drmModeGetCrtc) NOTHING(drmModeGetEncoder) NOTHING(drmModeGetPlane) NOTHING(drmModeGetPlaneResources)
NOTHING(drmModeGetProperty) NOTHING(drmModeGetPropertyBlob) NOTHING(drmModeGetResources)
NOTHING(drmModeObjectGetProperties)
