/* Linker script for MeoOS programs (C and Rust). Programs are static and linked at USER_BASE.
 * Code and constants are page aligned in the file, so the kernel maps system apps straight from its image. */
ENTRY(_start)

PHDRS
{
  text   PT_LOAD FILEHDR PHDRS FLAGS(5);
  rodata PT_LOAD FLAGS(4);
  data   PT_LOAD FLAGS(6);
  note   PT_NOTE FLAGS(4);
}

SECTIONS
{
  . = C3_USER_BASE + SIZEOF_HEADERS;     /* arch.mk: USER_BASE of the architecture */
  .text : { KEEP(*(.text.entry)) *(.text .text.*) } :text
  . = ALIGN(4096);
  .rodata : { *(.rodata .rodata.*) } :rodata
  /* the app's manifest: an ELF note named "c3os", type 1 (read by the loader, used by the sandbox) */
  .note.c3os : { KEEP(*(.note.c3os)) } :rodata :note
  .eh_frame_hdr : { *(.eh_frame_hdr) } :rodata
  . = ALIGN(4096);
  .data : { *(.data .data.*) *(.got .got.*) } :data
  .bss : { *(.bss .bss.* COMMON) . = ALIGN(16); } :data
  _end = .;
  /DISCARD/ : { *(.comment) *(.eh_frame) *(.ARM.exidx*) *(.note.GNU-stack) *(.note.gnu.*) }
}
