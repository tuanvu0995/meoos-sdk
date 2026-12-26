/* Program entry. The kernel leaves argc, argv, envp and the auxiliary vector on the stack (as Linux does). */
    .section .text.entry, "ax"
    .global _start
    .type _start, @function
_start:
    xorl    %ebp, %ebp
    movq    %rsp, %rdi
    andq    $-16, %rsp
    call    __c3_start          /* does not return */
    ud2
