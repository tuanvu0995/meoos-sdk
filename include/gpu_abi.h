/* The structures and numbers of /dev/gpu0 (docs/gpu-device.md): the part of the Linux DRM and virtgpu
 * interface that Mesa's drivers call, with Linux's values and layouts. Used by the kernel and by programs.
 *
 * The DRM structures and numbers are those of Linux's drm.h, and struct sync_merge_data with SYNC_IOC_MERGE
 * those of Mesa's src/util/libsync.h, both under this license:
 *
 * Copyright 1999 Precision Insight, Inc., Cedar Park, Texas.
 * Copyright 2000 VA Linux Systems, Inc., Sunnyvale, California.
 * Copyright 2015-2016 Collabora Ltd.
 * Copyright 2012 Google, Inc.
 * All rights reserved.
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
 * documentation files (the "Software"), to deal in the Software without restriction, including without
 * limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the
 * Software, and to permit persons to whom the Software is furnished to do so, subject to the following
 * conditions:
 *
 * The above copyright notice and this permission notice (including the next paragraph) shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
 * TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL
 * THE COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
 * TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE. */
#pragma once
#include <stdint.h>

/* An ioctl number: direction, size of the argument, type 'd' and number, as Linux encodes them */
#define GPU_IOC_WRITE           1u
#define GPU_IOC_READ            2u
#define GPU_IOC(dir, nr, type)  ((dir) << 30 | (uint32_t)sizeof(type) << 16 | (uint32_t)'d' << 8 | (nr))
#define GPU_IOW(nr, type)       GPU_IOC(GPU_IOC_WRITE, nr, type)
#define GPU_IOWR(nr, type)      GPU_IOC(GPU_IOC_WRITE | GPU_IOC_READ, nr, type)

/* ---- DRM, any driver ---- */
#define DRM_NR_VERSION          0x00
#define DRM_NR_GEM_CLOSE        0x09
#define DRM_NR_GET_CAP          0x0c
#define DRM_NR_DRIVER_FIRST     0x40    /* 0x40 to 0x9f belong to the driver */
#define DRM_NR_DRIVER_END       0xa0

struct drm_version {
    int32_t major, minor, patchlevel;
    uint64_t name_len, name;            /* in: room; out: length. A pointer, not NUL terminated */
    uint64_t date_len, date;
    uint64_t desc_len, desc;
};
struct drm_get_cap { uint64_t capability, value; };
struct drm_gem_close { uint32_t handle, pad; };

#define DRM_CAP_PRIME               0x05
#define DRM_CAP_TIMESTAMP_MONOTONIC 0x06
#define DRM_CAP_SYNCOBJ             0x13
#define DRM_CAP_SYNCOBJ_TIMELINE    0x14

#define DRM_IOCTL_VERSION           GPU_IOWR(DRM_NR_VERSION, struct drm_version)
#define DRM_IOCTL_GET_CAP           GPU_IOWR(DRM_NR_GET_CAP, struct drm_get_cap)
#define DRM_IOCTL_GEM_CLOSE         GPU_IOW(DRM_NR_GEM_CLOSE, struct drm_gem_close)

/* The device file's numbers: those of Linux's first render node, /dev/dri/renderD128 */
#define GPU_DEV_MAJOR               226
#define GPU_DEV_MINOR               128
/* MeoOS's own call, at the end of DRM's range, which Linux does not use: where the device is, which Linux tells
 * through /sys. libdrm asks it (tools/libdrm). The rest is 0 for a device that is not on a PCI bus. */
#define DRM_NR_MEOOS_DEVICE         0xff
#define DRM_MEOOS_BUS_PLATFORM      0
#define DRM_MEOOS_BUS_PCI           1
struct drm_meoos_device {
    uint16_t bustype, domain;
    uint8_t bus, dev, func, revision;
    uint16_t vendor, device, subvendor, subdevice;
};
#define DRM_IOCTL_MEOOS_DEVICE      GPU_IOC(GPU_IOC_READ, DRM_NR_MEOOS_DEVICE, struct drm_meoos_device)

/* ---- buffers as descriptors (drivers with GPU_FEATURE_PRIME) ---- */
#define DRM_NR_PRIME_HANDLE_TO_FD   0x2d
#define DRM_NR_PRIME_FD_TO_HANDLE   0x2e
#define DRM_PRIME_CAP_IMPORT        0x1
#define DRM_PRIME_CAP_EXPORT        0x2
#define DRM_RDWR                    02          /* O_RDWR: the descriptor may be mapped for writing */
#define DRM_CLOEXEC                 02000000    /* O_CLOEXEC */
struct drm_prime_handle { uint32_t handle, flags; int32_t fd; };
#define DRM_IOCTL_PRIME_HANDLE_TO_FD    GPU_IOWR(DRM_NR_PRIME_HANDLE_TO_FD, struct drm_prime_handle)
#define DRM_IOCTL_PRIME_FD_TO_HANDLE    GPU_IOWR(DRM_NR_PRIME_FD_TO_HANDLE, struct drm_prime_handle)

/* ioctl() of a buffer's descriptor: before and after the processor reads or writes it in a mapping; its fences as a
 * sync file, or a sync file's fences onto it. Numbers and layout of Linux's dma-buf.h (NOTICE.md). */
struct dma_buf_sync { uint64_t flags; };                    /* DMA_BUF_SYNC_*, with _END when it is done */
struct dma_buf_sync_file { uint32_t flags; int32_t fd; };   /* fd: out for export, in for import */
#define DMA_BUF_SYNC_READ       (1u << 0)
#define DMA_BUF_SYNC_WRITE      (1u << 1)
#define DMA_BUF_SYNC_RW         (DMA_BUF_SYNC_READ | DMA_BUF_SYNC_WRITE)
#define DMA_BUF_SYNC_END        (1u << 2)
#define DMA_BUF_IOCTL_SYNC  (1u << 30 | (uint32_t)sizeof(struct dma_buf_sync) << 16 | (uint32_t)'b' << 8 | 0u)
#define DMA_BUF_IOCTL_EXPORT_SYNC_FILE \
    (3u << 30 | (uint32_t)sizeof(struct dma_buf_sync_file) << 16 | (uint32_t)'b' << 8 | 2u)
#define DMA_BUF_IOCTL_IMPORT_SYNC_FILE \
    (1u << 30 | (uint32_t)sizeof(struct dma_buf_sync_file) << 16 | (uint32_t)'b' << 8 | 3u)

/* ---- syncobjs (drivers with GPU_FEATURE_SYNCOBJ) ---- */
#define DRM_NR_SYNCOBJ_CREATE           0xbf
#define DRM_NR_SYNCOBJ_DESTROY          0xc0
#define DRM_NR_SYNCOBJ_HANDLE_TO_FD     0xc1
#define DRM_NR_SYNCOBJ_FD_TO_HANDLE     0xc2
#define DRM_NR_SYNCOBJ_WAIT             0xc3
#define DRM_NR_SYNCOBJ_RESET            0xc4
#define DRM_NR_SYNCOBJ_SIGNAL           0xc5
#define DRM_NR_SYNCOBJ_TIMELINE_WAIT    0xca
#define DRM_NR_SYNCOBJ_QUERY            0xcb
#define DRM_NR_SYNCOBJ_TRANSFER         0xcc
#define DRM_NR_SYNCOBJ_TIMELINE_SIGNAL  0xcd

#define DRM_SYNCOBJ_CREATE_SIGNALED                         (1 << 0)
#define DRM_SYNCOBJ_FD_TO_HANDLE_FLAGS_IMPORT_SYNC_FILE     (1 << 0)
#define DRM_SYNCOBJ_HANDLE_TO_FD_FLAGS_EXPORT_SYNC_FILE     (1 << 0)
#define DRM_SYNCOBJ_WAIT_FLAGS_WAIT_ALL                     (1 << 0)
#define DRM_SYNCOBJ_WAIT_FLAGS_WAIT_FOR_SUBMIT              (1 << 1)
#define DRM_SYNCOBJ_WAIT_FLAGS_WAIT_AVAILABLE               (1 << 2)
#define DRM_SYNCOBJ_WAIT_FLAGS_WAIT_DEADLINE                (1 << 3)    /* accepted, the deadline is not used */
#define DRM_SYNCOBJ_QUERY_FLAGS_LAST_SUBMITTED              (1 << 0)

struct drm_syncobj_create { uint32_t handle, flags; };
struct drm_syncobj_destroy { uint32_t handle, pad; };
struct drm_syncobj_handle { uint32_t handle, flags; int32_t fd; uint32_t pad; };
struct drm_syncobj_transfer { uint32_t src_handle, dst_handle; uint64_t src_point, dst_point; uint32_t flags, pad; };
struct drm_syncobj_wait {
    uint64_t handles;
    int64_t timeout_nsec;               /* a time of CLOCK_MONOTONIC */
    uint32_t count_handles, flags, first_signaled, pad;
    uint64_t deadline_nsec;
};
struct drm_syncobj_timeline_wait {
    uint64_t handles, points;
    int64_t timeout_nsec;
    uint32_t count_handles, flags, first_signaled, pad;
    uint64_t deadline_nsec;
};
struct drm_syncobj_array { uint64_t handles; uint32_t count_handles, pad; };
struct drm_syncobj_timeline_array { uint64_t handles, points; uint32_t count_handles, flags; };

#define DRM_IOCTL_SYNCOBJ_CREATE        GPU_IOWR(DRM_NR_SYNCOBJ_CREATE, struct drm_syncobj_create)
#define DRM_IOCTL_SYNCOBJ_DESTROY       GPU_IOWR(DRM_NR_SYNCOBJ_DESTROY, struct drm_syncobj_destroy)
#define DRM_IOCTL_SYNCOBJ_HANDLE_TO_FD  GPU_IOWR(DRM_NR_SYNCOBJ_HANDLE_TO_FD, struct drm_syncobj_handle)
#define DRM_IOCTL_SYNCOBJ_FD_TO_HANDLE  GPU_IOWR(DRM_NR_SYNCOBJ_FD_TO_HANDLE, struct drm_syncobj_handle)
#define DRM_IOCTL_SYNCOBJ_WAIT          GPU_IOWR(DRM_NR_SYNCOBJ_WAIT, struct drm_syncobj_wait)
#define DRM_IOCTL_SYNCOBJ_RESET         GPU_IOWR(DRM_NR_SYNCOBJ_RESET, struct drm_syncobj_array)
#define DRM_IOCTL_SYNCOBJ_SIGNAL        GPU_IOWR(DRM_NR_SYNCOBJ_SIGNAL, struct drm_syncobj_array)
#define DRM_IOCTL_SYNCOBJ_TIMELINE_WAIT GPU_IOWR(DRM_NR_SYNCOBJ_TIMELINE_WAIT, struct drm_syncobj_timeline_wait)
#define DRM_IOCTL_SYNCOBJ_QUERY         GPU_IOWR(DRM_NR_SYNCOBJ_QUERY, struct drm_syncobj_timeline_array)
#define DRM_IOCTL_SYNCOBJ_TRANSFER      GPU_IOWR(DRM_NR_SYNCOBJ_TRANSFER, struct drm_syncobj_transfer)
#define DRM_IOCTL_SYNCOBJ_TIMELINE_SIGNAL \
    GPU_IOWR(DRM_NR_SYNCOBJ_TIMELINE_SIGNAL, struct drm_syncobj_timeline_array)

/* ioctl() of a sync file: a new one that has signalled when both have */
struct sync_merge_data { char name[32]; int32_t fd2, fence; uint32_t flags, pad; };
#define SYNC_IOC_MERGE  (3u << 30 | (uint32_t)sizeof(struct sync_merge_data) << 16 | (uint32_t)'>' << 8 | 3u)

/* Answered by test builds of the kernel only: give this file GPU_FEATURE_* that its driver does not offer, to try the core (gputest) */
#define DRM_NR_TEST_FEATURES    0x3e
struct drm_test_features { uint64_t features; };
#define DRM_IOCTL_TEST_FEATURES GPU_IOW(DRM_NR_TEST_FEATURES, struct drm_test_features)
/* Test builds only: a file with this feature bit leaves the caching of its new buffers to be chosen, with the
 * ioctl below ('cache' is an enum gpu_cache of include/gpu.h: 0 write back, 1 write combining, 2 uncached) */
#define GPU_FEATURE_TEST_CACHE  0x80000000u
#define DRM_NR_TEST_SET_CACHE   0x3d
struct drm_test_cache { uint32_t handle, cache; };
#define DRM_IOCTL_TEST_SET_CACHE GPU_IOW(DRM_NR_TEST_SET_CACHE, struct drm_test_cache)

/* Test builds only: a submission on the buffers of 'handles', used as 'flags' say (GPU_HOLD_* of include/gpu.h),
 * that signals when DRM_IOCTL_TEST_SIGNAL names its slot, or when the file is closed. Out: its sync file, how
 * many unsignalled fences it waits for and, with GPU_TEST_WAIT, what that wait answered. With GPU_TEST_KEEP the
 * close leaves it pending, as a device that is still working does, and any file can signal it. */
#define GPU_TEST_FENCES         4       /* per file, not yet signalled */
#define GPU_TEST_HELD           4       /* buffers one of them names */
#define GPU_TEST_KEPT           2       /* GPU_TEST_KEEP fences in the system; their slots are GPU_TEST_FENCES up */
#define GPU_TEST_WAIT           1u
#define GPU_TEST_KEEP           2u
#define DRM_NR_TEST_FENCE       0x3b
#define DRM_NR_TEST_SIGNAL      0x3c
struct drm_test_fence {
    uint64_t handles, flags;            /* two arrays of 'count' uint32_t */
    uint32_t count, mode;               /* GPU_TEST_WAIT, GPU_TEST_KEEP */
    int32_t fd, waited;
    uint32_t slot, deps;
};
struct drm_test_signal { uint32_t slot, pad; };
#define DRM_IOCTL_TEST_FENCE    GPU_IOWR(DRM_NR_TEST_FENCE, struct drm_test_fence)
#define DRM_IOCTL_TEST_SIGNAL   GPU_IOW(DRM_NR_TEST_SIGNAL, struct drm_test_signal)

/* ---- i915 (Intel): numbers and layouts of Linux's i915_drm.h (NOTICE.md) ---- */
#define I915_NR_GETPARAM            0x46
#define I915_NR_GEM_CREATE          0x5b
#define I915_NR_GEM_EXECBUFFER2     0x69
#define I915_NR_GET_RESET_STATS     0x72
#define I915_NR_REG_READ            0x71
#define I915_NR_GEM_CREATE_EXT      0x7c
#define I915_NR_GEM_MMAP_OFFSET     0x64
#define I915_NR_GEM_CONTEXT_CREATE  0x6d
#define I915_NR_GEM_CONTEXT_DESTROY 0x6e
#define I915_NR_GEM_CONTEXT_GETPARAM 0x74
#define I915_NR_GEM_CONTEXT_SETPARAM 0x75
#define I915_NR_QUERY               0x79

struct drm_i915_getparam { int32_t param; uint32_t pad; uint64_t value; };  /* value: where to write an int */

#define I915_PARAM_CHIPSET_ID                   4
#define I915_PARAM_HAS_EXECBUF2                 9
#define I915_PARAM_HAS_WAIT_TIMEOUT             19
#define I915_PARAM_REVISION                     32
#define I915_PARAM_HAS_EXEC_SOFTPIN             37
#define I915_PARAM_MMAP_GTT_VERSION             40
#define I915_PARAM_HUC_STATUS                   42
#define I915_PARAM_HAS_EXEC_ASYNC               43
#define I915_PARAM_HAS_EXEC_CAPTURE             45
#define I915_PARAM_HAS_EXEC_FENCE_ARRAY         49
#define I915_PARAM_HAS_CONTEXT_ISOLATION        50
#define I915_PARAM_CS_TIMESTAMP_FREQUENCY       51
#define I915_PARAM_HAS_EXEC_TIMELINE_FENCES     55
#define I915_PARAM_HAS_USERPTR_PROBE            56
#define I915_PARAM_PXP_STATUS                   58
#define I915_PARAM_HAS_CONTEXT_FREQ_HINT        59

#define I915_CONTEXT_PARAM_GTT_SIZE             0x3
#define I915_CONTEXT_PARAM_PRIORITY             0x6
#define I915_CONTEXT_PARAM_RECOVERABLE          0x8
#define I915_CONTEXT_PARAM_VM                   0x9
#define I915_CONTEXT_PARAM_ENGINES              0xa
#define I915_CONTEXT_PARAM_PROTECTED_CONTENT    0xd
struct drm_i915_gem_context_param { uint32_t ctx_id, size; uint64_t param, value; };
#define I915_CONTEXT_CREATE_FLAGS_USE_EXTENSIONS    (1u << 0)
#define I915_CONTEXT_CREATE_FLAGS_SINGLE_TIMELINE   (1u << 1)
#define I915_CONTEXT_CREATE_EXT_SETPARAM            0
struct drm_i915_gem_context_create { uint32_t ctx_id, pad; };
struct drm_i915_gem_context_create_ext { uint32_t ctx_id, flags; uint64_t extensions; };
struct drm_i915_gem_context_destroy { uint32_t ctx_id, pad; };
struct i915_user_extension { uint64_t next_extension; uint32_t name, flags, rsvd[4]; };
struct drm_i915_gem_context_create_ext_setparam {
    struct i915_user_extension base;
    struct drm_i915_gem_context_param param;
};
struct i915_engine_class_instance { uint16_t engine_class, engine_instance; };
struct i915_context_param_engines { uint64_t extensions; };          /* struct i915_engine_class_instance follow */

#define I915_ENGINE_CLASS_RENDER    0
#define I915_ENGINE_CLASS_COPY      1
#define I915_MEMORY_CLASS_SYSTEM    0

#define DRM_I915_QUERY_TOPOLOGY_INFO    1
#define DRM_I915_QUERY_ENGINE_INFO      2
#define DRM_I915_QUERY_MEMORY_REGIONS   4
#define DRM_I915_QUERY_HWCONFIG_BLOB    5
/* length: 0 in asks for the size; a negative value out is that item's -errno */
struct drm_i915_query_item { uint64_t query_id; int32_t length; uint32_t flags; uint64_t data_ptr; };
struct drm_i915_query { uint32_t num_items, flags; uint64_t items_ptr; };
struct drm_i915_query_topology_info {                       /* masks follow */
    uint16_t flags, max_slices, max_subslices, max_eus_per_subslice;
    uint16_t subslice_offset, subslice_stride, eu_offset, eu_stride;
};
struct drm_i915_engine_info {
    uint16_t engine_class, engine_instance;
    uint32_t rsvd0;
    uint64_t flags, capabilities;
    uint16_t logical_instance, rsvd1[3];
    uint64_t rsvd2[3];
};
#define I915_ENGINE_INFO_HAS_LOGICAL_INSTANCE   1
struct drm_i915_query_engine_info { uint32_t num_engines, rsvd[3]; };         /* engines follow */
struct drm_i915_memory_region_info {
    uint16_t memory_class, memory_instance;
    uint32_t rsvd0;
    uint64_t probed_size, unallocated_size;
    uint64_t probed_cpu_visible_size, unallocated_cpu_visible_size, rsvd1[6];
};
struct drm_i915_query_memory_regions { uint32_t num_regions, rsvd[3]; };      /* regions follow */

struct drm_i915_gem_create { uint64_t size; uint32_t handle, pad; };       /* size: rounded up on return */

#define I915_GEM_CREATE_EXT_MEMORY_REGIONS      0
#define I915_GEM_CREATE_EXT_PROTECTED_CONTENT   1
#define I915_GEM_CREATE_EXT_SET_PAT             2
struct drm_i915_gem_create_ext { uint64_t size; uint32_t handle, flags; uint64_t extensions; };
struct drm_i915_gem_memory_class_instance { uint16_t memory_class, memory_instance; };
struct drm_i915_gem_create_ext_memory_regions {
    struct i915_user_extension base;
    uint32_t pad, num_regions;
    uint64_t regions;
};
struct drm_i915_reset_stats { uint32_t ctx_id, flags, reset_count, batch_active, batch_pending, pad; };

/* REG_READ: the one register it reads here is the render engine's timestamp, at this offset; the low bit asks for
 * all 8 bytes */
struct drm_i915_reg_read { uint64_t offset, val; };
#define I915_REG_READ_TIMESTAMP     0x2358u
#define I915_REG_READ_8B_WA         1u

struct drm_i915_gem_exec_object2 {
    uint32_t handle, relocation_count;
    uint64_t relocs_ptr, alignment, offset, flags, rsvd1, rsvd2;
};
#define EXEC_OBJECT_WRITE                   (1u << 2)
#define EXEC_OBJECT_SUPPORTS_48B_ADDRESS    (1u << 3)
#define EXEC_OBJECT_PINNED                  (1u << 4)
#define EXEC_OBJECT_ASYNC                   (1u << 6)
#define EXEC_OBJECT_CAPTURE                 (1u << 7)
struct drm_i915_gem_execbuffer2 {
    uint64_t buffers_ptr;
    uint32_t buffer_count, batch_start_offset, batch_len, DR1, DR4, num_cliprects;
    uint64_t cliprects_ptr, flags, rsvd1, rsvd2;
};
#define I915_EXEC_RING_MASK         0x3f
#define I915_EXEC_DEFAULT           0
#define I915_EXEC_RENDER            1
#define I915_EXEC_BLT               3
#define I915_EXEC_NO_RELOC          (1u << 11)
#define I915_EXEC_HANDLE_LUT        (1u << 12)
#define I915_EXEC_BATCH_FIRST       (1u << 18)
#define I915_EXEC_FENCE_ARRAY       (1u << 19)
#define I915_EXEC_USE_EXTENSIONS    (1u << 21)
struct drm_i915_gem_exec_fence { uint32_t handle, flags; };
#define I915_EXEC_FENCE_WAIT        (1u << 0)
#define I915_EXEC_FENCE_SIGNAL      (1u << 1)
#define DRM_I915_GEM_EXECBUFFER_EXT_TIMELINE_FENCES     0
struct drm_i915_gem_execbuffer_ext_timeline_fences {
    struct i915_user_extension base;
    uint64_t fence_count, handles_ptr, values_ptr;
};

#define I915_MMAP_OFFSET_WC         1
#define I915_MMAP_OFFSET_WB         2
#define I915_MMAP_OFFSET_UC         3
struct drm_i915_gem_mmap_offset {
    uint32_t handle, pad;
    uint64_t offset;                                    /* out: for mmap() */
    uint64_t flags, extensions;
};

#define DRM_IOCTL_I915_GETPARAM         GPU_IOWR(I915_NR_GETPARAM, struct drm_i915_getparam)
#define DRM_IOCTL_I915_QUERY            GPU_IOWR(I915_NR_QUERY, struct drm_i915_query)
#define DRM_IOCTL_I915_GEM_CONTEXT_GETPARAM \
    GPU_IOWR(I915_NR_GEM_CONTEXT_GETPARAM, struct drm_i915_gem_context_param)
#define DRM_IOCTL_I915_GEM_CONTEXT_SETPARAM \
    GPU_IOWR(I915_NR_GEM_CONTEXT_SETPARAM, struct drm_i915_gem_context_param)
#define DRM_IOCTL_I915_GEM_CONTEXT_CREATE \
    GPU_IOWR(I915_NR_GEM_CONTEXT_CREATE, struct drm_i915_gem_context_create)
#define DRM_IOCTL_I915_GEM_CONTEXT_CREATE_EXT \
    GPU_IOWR(I915_NR_GEM_CONTEXT_CREATE, struct drm_i915_gem_context_create_ext)
#define DRM_IOCTL_I915_GEM_CONTEXT_DESTROY \
    GPU_IOW(I915_NR_GEM_CONTEXT_DESTROY, struct drm_i915_gem_context_destroy)
#define DRM_IOCTL_I915_GEM_EXECBUFFER2 \
    GPU_IOW(I915_NR_GEM_EXECBUFFER2, struct drm_i915_gem_execbuffer2)
#define DRM_IOCTL_I915_GET_RESET_STATS  GPU_IOWR(I915_NR_GET_RESET_STATS, struct drm_i915_reset_stats)
#define DRM_IOCTL_I915_REG_READ         GPU_IOWR(I915_NR_REG_READ, struct drm_i915_reg_read)
#define DRM_IOCTL_I915_GEM_CREATE_EXT   GPU_IOWR(I915_NR_GEM_CREATE_EXT, struct drm_i915_gem_create_ext)
#define DRM_IOCTL_I915_GEM_CREATE       GPU_IOWR(I915_NR_GEM_CREATE, struct drm_i915_gem_create)
#define DRM_IOCTL_I915_GEM_MMAP_OFFSET  GPU_IOWR(I915_NR_GEM_MMAP_OFFSET, struct drm_i915_gem_mmap_offset)

/* ---- virtgpu ---- */
#define VIRTGPU_NR_MAP                  0x41
#define VIRTGPU_NR_EXECBUFFER           0x42
#define VIRTGPU_NR_GETPARAM             0x43
#define VIRTGPU_NR_RESOURCE_INFO        0x45
#define VIRTGPU_NR_GET_CAPS             0x49
#define VIRTGPU_NR_RESOURCE_CREATE_BLOB 0x4a
#define VIRTGPU_NR_CONTEXT_INIT         0x4b

struct drm_virtgpu_map { uint64_t offset; uint32_t handle, pad; };

#define VIRTGPU_EXECBUF_FENCE_FD_OUT    0x02
#define VIRTGPU_EXECBUF_RING_IDX        0x04
struct drm_virtgpu_execbuffer {
    uint32_t flags, size;
    uint64_t command, bo_handles;
    uint32_t num_bo_handles;
    int32_t  fence_fd;
    uint32_t ring_idx, syncobj_stride, num_in_syncobjs, num_out_syncobjs;
    uint64_t in_syncobjs, out_syncobjs;
};

#define VIRTGPU_PARAM_3D_FEATURES       1
#define VIRTGPU_PARAM_CAPSET_QUERY_FIX  2
#define VIRTGPU_PARAM_RESOURCE_BLOB     3
#define VIRTGPU_PARAM_HOST_VISIBLE      4
#define VIRTGPU_PARAM_CROSS_DEVICE      5
#define VIRTGPU_PARAM_CONTEXT_INIT      6
#define VIRTGPU_PARAM_SUPPORTED_CAPSETS 7
#define VIRTGPU_PARAM_BLOB_ALIGNMENT    9
struct drm_virtgpu_getparam { uint64_t param, value; };    /* value: where to write an int */

struct drm_virtgpu_resource_info { uint32_t bo_handle, res_handle, size, blob_mem; };

#define VIRTGPU_CAPSET_VENUS            4
struct drm_virtgpu_get_caps { uint32_t cap_set_id, cap_set_ver; uint64_t addr; uint32_t size, pad; };

#define VIRTGPU_BLOB_MEM_HOST3D         2
#define VIRTGPU_BLOB_FLAG_USE_MAPPABLE  1
#define VIRTGPU_BLOB_FLAG_USE_SHAREABLE 2
struct drm_virtgpu_resource_create_blob {
    uint32_t blob_mem, blob_flags, bo_handle, res_handle;
    uint64_t size;
    uint32_t pad, cmd_size;
    uint64_t cmd, blob_id;
};

#define VIRTGPU_CONTEXT_PARAM_CAPSET_ID         1
#define VIRTGPU_CONTEXT_PARAM_NUM_RINGS         2
#define VIRTGPU_CONTEXT_PARAM_POLL_RINGS_MASK   3
struct drm_virtgpu_context_set_param { uint64_t param, value; };
struct drm_virtgpu_context_init { uint32_t num_params, pad; uint64_t ctx_set_params; };

#define DRM_IOCTL_VIRTGPU_MAP           GPU_IOWR(VIRTGPU_NR_MAP, struct drm_virtgpu_map)
#define DRM_IOCTL_VIRTGPU_EXECBUFFER    GPU_IOWR(VIRTGPU_NR_EXECBUFFER, struct drm_virtgpu_execbuffer)
#define DRM_IOCTL_VIRTGPU_GETPARAM      GPU_IOWR(VIRTGPU_NR_GETPARAM, struct drm_virtgpu_getparam)
#define DRM_IOCTL_VIRTGPU_RESOURCE_INFO GPU_IOWR(VIRTGPU_NR_RESOURCE_INFO, struct drm_virtgpu_resource_info)
#define DRM_IOCTL_VIRTGPU_GET_CAPS      GPU_IOWR(VIRTGPU_NR_GET_CAPS, struct drm_virtgpu_get_caps)
#define DRM_IOCTL_VIRTGPU_RESOURCE_CREATE_BLOB \
    GPU_IOWR(VIRTGPU_NR_RESOURCE_CREATE_BLOB, struct drm_virtgpu_resource_create_blob)
#define DRM_IOCTL_VIRTGPU_CONTEXT_INIT  GPU_IOWR(VIRTGPU_NR_CONTEXT_INIT, struct drm_virtgpu_context_init)
