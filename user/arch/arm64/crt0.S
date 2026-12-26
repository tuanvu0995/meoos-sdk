/* Program entry. The kernel leaves argc, argv, envp and the auxiliary vector on the stack (as Linux does). */
    .section .text.entry, "ax"
    .global _start
    .type _start, %function
_start:
    mov     x29, #0
    mov     x30, #0
    mov     x0, sp
    bl      __c3_start          /* does not return */
    brk     #1
