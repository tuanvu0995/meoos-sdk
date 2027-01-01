# The C library for apps (libc3.a). One list of sources and flags, used by this repository's Makefile and by
# MeoOS (user/user.mk), which has this repository as its sdk/ submodule.
#
# Before including: BUILD (output directory), ARCH, CROSS, CC, OPT, the variables of arch/$(ARCH)/user.mk, and
# SDK, the path of this repository as the including make sees it, with a slash ("sdk/"), or empty here.
# AUDIO=1 builds the sound calls in. The includer may add to USER_CFLAGS afterwards.

USER_CFLAGS := $(USER_ARCH_CFLAGS) $(OPT) -ffreestanding -nostdlib -MMD -MP -Wall -Wextra -Wno-unused-parameter \
               -ffunction-sections -fdata-sections -DC3_USER -I$(SDK)user/include -I$(SDK)user/arch/$(ARCH) \
               -I$(SDK)arch/$(ARCH) -I$(SDK)include -I$(SDK)third_party/monocypher \
               $(if $(filter 1,$(AUDIO)),-DCONFIG_AUDIO)
USER_LDFLAGS := -static -nostdlib -Wl,-T,$(SDK)user/app.ld -Wl,--gc-sections $(USER_ARCH_LDFLAGS) -Wl,-u,_start \
                -Wl,--no-warn-rwx-segments

# The drawing library, the icons and the string/format code are built for the kernel and for programs from the
# same sources (a program links only the icons it uses: --gc-sections)
USER_SRCS := $(patsubst %,$(SDK)%,lib/string.c lib/printf.c lib/sha256.c lib/md5.c lib/utf8.c lib/avatars.c lib/repo_list.c lib/driver_list.c \
               gui/gfx.c gui/icons12.c lib/appicon.c kernel/sandbox_core.c kernel/driver_missing.c kernel/pkg_format.c \
               user/arch/$(ARCH)/crt0.S third_party/monocypher/monocypher.c third_party/monocypher/monocypher-ed25519.c) \
             $(wildcard $(SDK)user/lib/*.c) $(wildcard $(SDK)user/arch/$(ARCH)/*.c)
USER_OBJS := $(patsubst %,$(BUILD)/user/%.o,$(USER_SRCS))
USER_LIB  := $(BUILD)/user/libc3.a

$(BUILD)/user/$(SDK)third_party/%.c.o: USER_CFLAGS += -w

$(BUILD)/user/$(SDK)kernel/driver_missing.c.o: USER_CFLAGS += -isystem $(SDK)include/libc
# the one file of the library on vector registers (user/lib/gfx_simd.c: NEON, SSE2 and AVX2 chosen at run time).
# Its 32-byte vectors pass only between always-inlined functions, so GCC's note on their calling convention is moot.
$(BUILD)/user/$(SDK)user/lib/gfx_simd.c.o: USER_CFLAGS := $(filter-out -mgeneral-regs-only,$(USER_CFLAGS)) -Wno-psabi

$(BUILD)/user/%.c.o: %.c
	@mkdir -p $(dir $@)
	$(CC) $(USER_CFLAGS) -c $< -o $@

$(BUILD)/user/%.S.o: %.S
	@mkdir -p $(dir $@)
	$(CC) $(USER_CFLAGS) -c $< -o $@

$(USER_LIB): $(USER_OBJS)
	@rm -f $@
	$(CROSS)ar rcs $@ $^

-include $(USER_OBJS:.o=.d)
