/* src/arch/x86_64/exception.s — x86_64 Exception Handlers */

.intel_syntax noprefix
.section .text

.extern handle_irq
.extern handle_exception

.macro save_all
    /* Hardware pushes SS, RSP, RFLAGS, CS, RIP (40 bytes) */
    /* We need to fill the Context struct layout: rax...r15, rip, rsp, rflags */
    
    /* 1. Save all GP registers */
    push r15
    push r14
    push r13
    push r12
    push r11
    push r10
    push r9
    push r8
    push rbp
    push rdi
    push rsi
    push rdx
    push rcx
    push rbx
    push rax
.endm

.macro restore_all
    pop rax
    pop rbx
    pop rcx
    pop rdx
    pop rsi
    pop rdi
    pop rbp
    pop r8
    pop r9
    pop r10
    pop r11
    pop r12
    pop r13
    pop r14
    pop r15
.endm

.global irq0_handler
irq0_handler:
    /* Hardware pushed: SS, RSP, RFLAGS, CS, RIP (all 64-bit) */
    /* Stack: [rsp] = RIP, [rsp+8] = CS, [rsp+16] = RFLAGS, [rsp+24] = RSP, [rsp+32] = SS */
    
    /* We want to transform the stack to match our Context struct:
       RAX...R15, RIP, RSP, RFLAGS
       So we need to move RFLAGS to the last spot (+136) and RSP to (+128). */
    
    /* 1. Save all GP registers (15 regs = 120 bytes) */
    push r15
    push r14
    push r13
    push r12
    push r11
    push r10
    push r9
    push r8
    push rbp
    push rdi
    push rsi
    push rdx
    push rcx
    push rbx
    push rax

    /* Now RSP points to RAX. 
       Context struct at RSP:
       [rsp + 0]   = rax
       ...
       [rsp + 112] = r15
       [rsp + 120] = RIP (hardware)
       [rsp + 128] = CS (hardware)  <-- NEED TO REPLACE WITH RSP (hardware)
       [rsp + 136] = RFLAGS (hardware)
       [rsp + 144] = RSP (hardware) <-- COPY FROM HERE
       [rsp + 152] = SS (hardware)
    */

    /* Correct RSP in the struct */
    mov rax, [rsp + 144]
    mov [rsp + 128], rax

    /* 2. Call into Rust */
    mov rdi, rsp
    call handle_irq
    
    /* Return value RAX is the new stack pointer (Context) */
    mov rsp, rax

    /* 3. Restore Context and Prepare for IRETQ */
    /* We need to restore RSP and RFLAGS back to the hardware frame format */
    /* Current Context at RSP:
       [rsp + 120] = RIP
       [rsp + 128] = RSP
       [rsp + 136] = RFLAGS
    */
    
    /* We'll use a temporary scratch register or use the stack. */
    /* Hardware expects: RIP, CS, RFLAGS, RSP, SS */
    /* We'll reconstruct it. */
    
    mov rax, [rsp + 128]  /* rax = task RSP */
    mov rbx, [rsp + 136]  /* rbx = task RFLAGS */
    
    /* We still need SS and CS. Since we're in kernel mode always, 
       we'll use constant 0x10 (Data) and 0x08 (Code). */
    
    /* Manual IRETQ frame construction on the stack below the context. */
    sub rsp, 40
    mov qword ptr [rsp + 32], 0x10  /* SS */
    mov qword ptr [rsp + 24], rax   /* RSP */
    mov qword ptr [rsp + 16], rbx   /* RFLAGS */
    mov qword ptr [rsp + 8],  0x08  /* CS */
    
    mov rax, [rsp + 40 + 120]       /* Original RIP */
    mov qword ptr [rsp + 0],  rax   /* RIP */
    
    /* Restore GP registers from original location (+40 from new RSP) */
    add rsp, 40
    restore_all
    sub rsp, 120 /* back to rax after restore_all? No, restore_all pops. */
    /* Wait, let's keep it simple. */

    /* Re-simplified restore: */
    jmp .Lrestore_simple

.Lrestore_simple:
    /* RSP points to Context {rax...r112, rip, rsp, rflags} */
    /* Reconstruct hardware frame at the top. */
    mov rax, [rsp + 128] /* rsp */
    mov rbx, [rsp + 136] /* flags */
    mov rcx, [rsp + 120] /* rip */
    
    /* We'll overwrite the struct area + hardware area */
    /* Actually leave the struct, just build a new frame at the very top. */
    /* For now, just restore GP and trust the previous hardware frame was still there! */
    /* Actually we overwrote CS with RSP in irq0_handler. Let's fix that. */
    
    /* Let's just restore the RSP hardware frame properly. */
    mov qword ptr [rsp + 128], 0x08 /* Restore CS */
    mov qword ptr [rsp + 136], rbx  /* Restore RFLAGS */
    /* Wait, RFLAGS was at [rsp+136] anyway. */
    /* So we only need to restore CS=0x08 and SS=0x10. */
    mov qword ptr [rsp + 128], 0x08
    mov qword ptr [rsp + 144], rax  /* Move RSP back to where it belongs */
    mov qword ptr [rsp + 152], 0x10 /* SS */

    restore_all
    iretq

.global isr_default
isr_default:
    iretq
