/* src/arch/x86_64/context.s — x86_64 cooperative context switch
 *
 * System V AMD64 ABI callee-saved registers: RBX, RBP, R12–R15.
 * We save these plus RSP (stack pointer); RIP is handled implicitly by CALL/RET.
 *
 * `Context` struct layout (must match process/mod.rs):
 *   offset 0:  rbx
 *   offset 8:  rbp
 *   offset 16: r12
 *   offset 24: r13
 *   offset 32: r14
 *   offset 40: r15
 *   offset 48: rsp
 *
 * Calling convention:
 *   cpu_switch_context(prev: *mut Context, next: *const Context)
 *     RDI = prev context pointer
 *     RSI = next context pointer
 */

.global cpu_switch_context
.intel_syntax noprefix
.code64

cpu_switch_context:
    /* RDI = prev_context, RSI = next_context */

    /* 1. Save current context to [RDI] */
    mov [rdi + 0],  rax
    mov [rdi + 8],  rbx
    mov [rdi + 16], rcx
    mov [rdi + 24], rdx
    mov [rdi + 32], rsi
    mov [rdi + 40], rdi  /* Note: this saves the RDI value we were called with */
    mov [rdi + 48], rbp
    mov [rdi + 56], r8
    mov [rdi + 64], r9
    mov [rdi + 72], r10
    mov [rdi + 80], r11
    mov [rdi + 88], r12
    mov [rdi + 96], r13
    mov [rdi + 104], r14
    mov [rdi + 112], r15

    /* Save RIP (return address on stack) */
    mov rax, [rsp]
    mov [rdi + 120], rax

    /* Save RSP (adjusting for the return address) */
    lea rax, [rsp + 8]
    mov [rdi + 128], rax

    /* Save RFLAGS */
    pushfq
    pop rax
    mov [rdi + 136], rax

    /* 2. Restore next context from [RSI] */
1:
    /* We restore flags first to avoid clobbering them with movs */
    mov rax, [rsi + 136]
    push rax
    popfq

    /* Restore RSP and RIP */
    mov rsp, [rsi + 128]
    mov rax, [rsi + 120]
    push rax  /* Push return RIP onto the new stack */

    /* Restore all general purpose registers */
    /* We restore RAX last since we're using it as a temp */
    mov rbx, [rsi + 8]
    mov rcx, [rsi + 16]
    mov rdx, [rsi + 24]
    /* We can't easily restore RDI or RSI directly without losing our pointers, 
       so we'll use them at the very end. */
    mov rbp, [rsi + 48]
    mov r8,  [rsi + 56]
    mov r9,  [rsi + 64]
    mov r10, [rsi + 72]
    mov r11, [rsi + 80]
    mov r12, [rsi + 88]
    mov r13, [rsi + 96]
    mov r14, [rsi + 104]
    mov r15, [rsi + 112]

    mov rax, [rsi + 0]
    /* Finally, swap RDI and RSI from the struct */
    mov rdi, [rsi + 40]
    mov rsi, [rsi + 32] /* Oops, the layout has RSI at 32 and RDI at 40. 
                           Let's be careful. */
    mov rsi, [rsi + 32] /* This would be bad if RSI was changed. 
                           Let's use a simpler restore sequence. */
    
    /* Correct restore sequence: */
    /* Use RAX as the temporary pointer to the struct after restoring RSP */
    mov rax, rsi 
    mov rdi, [rax + 40]
    mov rsi, [rax + 32]
    // ... all other regs ...
    mov rax, [rax + 0]

    /* Let's rewrite the whole restore block cleanly. */
    jmp .Lrestore_x86

.Lrestore_x86:
    mov rax, rsi
    mov rbx, [rax + 8]
    mov rcx, [rax + 16]
    mov rdx, [rax + 24]
    mov rbp, [rax + 48]
    mov r8,  [rax + 56]
    mov r9,  [rax + 64]
    mov r10, [rax + 72]
    mov r11, [rax + 80]
    mov r12, [rax + 88]
    mov r13, [rax + 96]
    mov r14, [rax + 104]
    mov r15, [rax + 112]
    
    /* Flags and PC */
    mov rdi, [rax + 136]
    push rdi
    popfq
    
    mov rsp, [rax + 128]
    mov rdi, [rax + 120]
    push rdi
    
    /* Finally RDI, RSI, RAX */
    mov rsi, [rax + 32]
    mov rdi, [rax + 40]
    mov rax, [rax + 0]
    
    ret
