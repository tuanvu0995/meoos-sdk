/* A replacement for libdrm.so.2 on MeoOS, for Mesa's Venus driver (MeoOS's docs/gpu-device.md). The real library finds
 * devices through /sys and symbolic links, which MeoOS does not have. This one knows the one device,
 * /dev/gpu0, and passes the ioctls on. Everything else that Mesa links against answers that it is not there. */
#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <xf86drm.h>

#define DEVICE "/dev/gpu0"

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

/* One device on the platform bus: no PCI ids, a render node and no primary one */
static drmDevicePtr device(void)
{
    static char none[] = "", render[] = DEVICE;
    static char *nodes[DRM_NODE_MAX] = { [DRM_NODE_PRIMARY] = none, [DRM_NODE_CONTROL] = none,
                                         [DRM_NODE_RENDER] = render };
    drmDevicePtr d = calloc(1, sizeof(*d));
    if (!d) return NULL;
    d->nodes = nodes;
    d->available_nodes = 1 << DRM_NODE_RENDER;
    d->bustype = DRM_BUS_PLATFORM;
    return d;
}

int drmGetDevices2(uint32_t flags, drmDevicePtr devices[], int max)
{
    if (!devices) return 1;
    if (max < 1 || !(devices[0] = device())) return 0;
    return 1;
}

int drmGetDevice2(int fd, uint32_t flags, drmDevicePtr *out)
{
    return (*out = device()) ? 0 : -ENOMEM;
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

/* ---- what Mesa links against and does not use on this device ----
 * Defined without the headers' prototypes: a caller sees -1 (or NULL) and ENOSYS. */
#define MISSING(name)   long stub_##name(void) __asm__(#name); long stub_##name(void) { errno = ENOSYS; return -1; }
#define NOTHING(name)   void *stub_##name(void) __asm__(#name); void *stub_##name(void) { errno = ENOSYS; return NULL; }

MISSING(drmAuthMagic) MISSING(drmCrtcGetSequence) MISSING(drmCrtcQueueSequence) MISSING(drmDropMaster)
MISSING(drmHandleEvent) MISSING(drmIsMaster) MISSING(drmSetClientCap) MISSING(drmSetMaster)
MISSING(drmPrimeFDToHandle)
MISSING(drmSyncobjCreate) MISSING(drmSyncobjDestroy) MISSING(drmSyncobjExportSyncFile)
MISSING(drmSyncobjFDToHandle) MISSING(drmSyncobjHandleToFD) MISSING(drmSyncobjImportSyncFile)
MISSING(drmSyncobjQuery2) MISSING(drmSyncobjReset) MISSING(drmSyncobjSignal) MISSING(drmSyncobjTimelineSignal)
MISSING(drmSyncobjTimelineWait) MISSING(drmSyncobjTransfer) MISSING(drmSyncobjWait)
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
