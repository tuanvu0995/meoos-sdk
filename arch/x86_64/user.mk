# How programs for MeoOS are compiled and linked on x86_64. Included by library.mk's users; MeoOS's
# arch/x86_64/arch.mk includes this file, so the flags have one home.

RUST_TARGET := x86_64-unknown-none
USER_ARCH_CFLAGS  := -m64 -march=x86-64 -mgeneral-regs-only -fno-pic -fno-pie -fno-stack-protector -fcf-protection=none
USER_ARCH_LDFLAGS := -Wl,-z,max-page-size=4096 -Wl,-z,noexecstack -Wl,--defsym=C3_USER_BASE=0x400000
USER_RUSTFLAGS    := -C link-arg=-zmax-page-size=4096 -C relocation-model=static \
                     -C link-arg=--defsym=C3_USER_BASE=0x400000
USER_HF_RUST_TARGET := x86_64-unknown-linux-musl
USER_HF_CFLAGS      := -m64 -march=x86-64 -fno-pic -fno-pie -fno-stack-protector -fcf-protection=none
USER_HF_RUSTFLAGS    = -C linker=rust-lld -C linker-flavor=ld.lld -C link-self-contained=no \
                       -C link-arg=-L$(abspath $(BUILD)/user/nolibc)
USER_HF_LINK_DEPS    = $(BUILD)/user/nolibc/libc.a
USER_CRATE_APPS     := wget awk pkgrepo
