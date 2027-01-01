/* What the Vulkan test programs of this folder do the same way on MeoOS (docs/vulkan-package.md). */
#pragma once
#include <stdlib.h>
#include <unistd.h>

/* The package's driver: Venus on virtio-gpu, ANV on an Intel GPU (the builds for ARM64 and for amd64) */
#ifdef __x86_64__
#define MEOOS_VULKAN_ICD "/data/apps/meo-vulkan/share/vulkan/icd.d/intel_icd.json"
#else
#define MEOOS_VULKAN_ICD "/data/apps/meo-vulkan/share/vulkan/icd.d/virtio_icd.json"
#endif

/* the manifest itself, not its folder: the program then needs no leave to list one */
#define MEOOS_VULKAN_LAYERS "/data/apps/meo-vulkan/share/vulkan/implicit_layer.d/meoos_wsi.json"

/* Tell the Vulkan loader where the package's driver and window-system layer are; call before vkCreateInstance. Without the package
 * (a disk made of the tree of build.sh) the loader looks in its usual places. */
static inline void meoos_vulkan_env(void)
{
    if (!access(MEOOS_VULKAN_ICD, R_OK)) setenv("VK_DRIVER_FILES", MEOOS_VULKAN_ICD, 0);
    if (!access(MEOOS_VULKAN_LAYERS, R_OK)) {
        setenv("VK_ADD_IMPLICIT_LAYER_PATH", MEOOS_VULKAN_LAYERS, 0);
        /* the loader refuses an instance extension it has never heard of, VK_MEOOS_surface, unless told not to */
        setenv("VK_LOADER_DISABLE_INST_EXT_FILTER", "1", 0);
    }
}
