.global cpu_switch_context

// extern "C" fn cpu_switch_context(prev: *mut Context, next: *const Context)
// x0 contains memory address of prev Context
// x1 contains memory address of next Context
cpu_switch_context:
    /* x0 = &prev->context_ptr, x1 = next_context_ptr */

    /* 1. Save current context to stack */
    sub sp, sp, #272
    stp x0,  x1,  [sp, #0]
    stp x2,  x3,  [sp, #16]
    stp x4,  x5,  [sp, #32]
    stp x6,  x7,  [sp, #48]
    stp x8,  x9,  [sp, #64]
    stp x10, x11, [sp, #80]
    stp x12, x13, [sp, #96]
    stp x14, x15, [sp, #112]
    stp x16, x17, [sp, #128]
    stp x18, x19, [sp, #144]
    stp x20, x21, [sp, #160]
    stp x22, x23, [sp, #176]
    stp x24, x25, [sp, #192]
    stp x26, x27, [sp, #208]
    stp x28, x29, [sp, #224]
    str x30,      [sp, #240]

    add x2, sp, #272
    str x2,       [sp, #248]    /* Saved SP */

    adr x2, .Lresume_point       /* Resume point is after the pop block */
    str x2,       [sp, #256]    /* ELR */

    mrs x2, daif
    str x2,       [sp, #264]    /* SPSR */

    /* 2. Update prev->context_ptr and switch to next stack */
    mov x2, sp
    str x2, [x0]
    mov sp, x1

    /* 3. Restore context from new stack */
    ldr x0,       [sp, #264]
    msr spsr_el1, x0
    
    ldp x0,  x1,  [sp, #0]
    ldp x2,  x3,  [sp, #16]
    ldp x4,  x5,  [sp, #32]
    ldp x6,  x7,  [sp, #48]
    ldp x8,  x9,  [sp, #64]
    ldp x10, x11, [sp, #80]
    ldp x12, x13, [sp, #96]
    ldp x14, x15, [sp, #112]
    ldp x16, x17, [sp, #128]
    ldp x18, x19, [sp, #144]
    ldp x20, x21, [sp, #160]
    ldp x22, x23, [sp, #176]
    ldp x24, x25, [sp, #192]
    ldp x26, x27, [sp, #208]
    ldp x28, x29, [sp, #224]
    ldr x30,      [sp, #240]

    /* 4. Branch to ELR while maintaining the stack frame until the jump */
    ldr x15, [sp, #256]         /* Load resume address into temporary x15 */
    add sp, sp, #272
    br x15                      /* Jump to task! */

.Lresume_point:
    ret
