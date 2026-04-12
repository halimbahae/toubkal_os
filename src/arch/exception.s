.global vector_table_el1
.extern handle_exception
.extern handle_irq

.macro save_context
    sub sp, sp, #272    /* sizeof(Context) */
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
    
    add x0, sp, #272
    str x0,       [sp, #248]    /* Saved SP */
    
    mrs x0, elr_el1
    str x0,       [sp, #256]    /* Saved PC */
    
    mrs x0, spsr_el1
    str x0,       [sp, #264]    /* Saved PSTATE (DAIF) */
.endm

.macro restore_context
    ldr x0,       [sp, #264]
    msr spsr_el1, x0
    ldr x0,       [sp, #256]
    msr elr_el1, x0
    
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
    
    add sp, sp, #272
.endm

.align 11
vector_table_el1:
    /* == Current EL with SP0 == */
    .align 7
    b sync_entry
    .align 7
    b irq_entry
    .align 7
    b sync_entry
    .align 7
    b sync_entry

    /* == Current EL with SPx == */
    .align 7
    b sync_entry
    .align 7
    b irq_entry
    .align 7
    b sync_entry
    .align 7
    b sync_entry

    /* == Lower EL == */
    .align 7
    b sync_entry
    .align 7
    b irq_entry
    .align 7
    b sync_entry
    .align 7
    b sync_entry

    /* == Lower EL AArch32 == */
    .align 7
    b sync_entry
    .align 7
    b irq_entry
    .align 7
    b sync_entry
    .align 7
    b sync_entry

sync_entry:
    save_context
    mov x0, sp
    bl handle_exception
    restore_context
    eret

irq_entry:
    save_context
    mov x0, sp
    bl handle_irq
    mov sp, x0    /* Update SP to the one returned by Rust (might be a different task's stack) */
    restore_context
    eret
