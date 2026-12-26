# How programs for SenOS are compiled and linked on arm64. Included by library.mk's users; SenOS's
# arch/arm64/arch.mk includes this file, so the flags have one home.

RUST_TARGET := aarch64-unknown-none-softfloat
USER_ARCH_CFLAGS  := -mcpu=cortex-a53+nocrc -mgeneral-regs-only -mno-outline-atomics -fno-pic -fno-pie
USER_ARCH_LDFLAGS := -Wl,-z,max-page-size=4096 -Wl,--defsym=C3_USER_BASE=0x100000000
USER_RUSTFLAGS    := -C link-arg=-zmax-page-size=4096 -C relocation-model=static -C link-arg=--defsym=C3_USER_BASE=0x100000000
USER_HF_RUST_TARGET := aarch64-unknown-none
USER_HF_CFLAGS      := -mcpu=cortex-a53+nocrc -mstrict-align -mno-outline-atomics -fno-pic -fno-pie
