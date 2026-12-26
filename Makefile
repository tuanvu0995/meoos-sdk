# The SenOS App SDK. `senapp` runs these targets; they can also be run by hand.
#   make            build the C library for apps, build/user/libc3.a
#   make check      check the interface lock and the generated files
BUILD ?= build
ARCH  ?= arm64
CROSS ?= $(if $(filter arm64,$(ARCH)),aarch64-elf-,x86_64-elf-)
CC    := $(CROSS)gcc
OPT   ?= -O2
PYTHON ?= python3
SDK :=

all: lib

include arch/$(ARCH)/user.mk
include library.mk

lib: $(USER_LIB)

# a header of the interface changed: look at the version (docs/versioning.md)
abi-check:
	$(PYTHON) tools/abi-check.py

check: abi-check
	$(PYTHON) tools/gentheme.py --check

# the generated tables of docs/sdk-api.md (needs `make docs-tools` once)
docs-tools:
	$(PYTHON) tools/apidoc.py install

docs-api:
	$(PYTHON) tools/apidoc.py write

clean:
	rm -rf $(BUILD)

.PHONY: all lib abi-check check docs-tools docs-api clean
