/* What the Vulkan test programs of this folder do the same way on MeoOS (docs/vulkan-package.md). */
#pragma once
#include <stdlib.h>
#include <unistd.h>

#define MEOOS_VULKAN_ICD "/data/apps/meo-vulkan/share/vulkan/icd.d/virtio_icd.json"

/* Tell the Vulkan loader where the package's driver is; call before vkCreateInstance. Without the package
 * (a disk made of the tree of build.sh) the loader looks in its usual places. */
static inline void meoos_vulkan_env(void)
{
    if (!access(MEOOS_VULKAN_ICD, R_OK)) setenv("VK_DRIVER_FILES", MEOOS_VULKAN_ICD, 0);
}
