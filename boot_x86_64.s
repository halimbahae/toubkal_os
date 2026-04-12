/* boot_x86_64.s — Multiboot2 boot stub for ToubkalOS on x86_64
 *
 * When QEMU loads the kernel with `-kernel`, it acts as a multiboot2
 * bootloader and jumps to the ELF entry point with:
 *   EAX = 0x36D76289 (multiboot2 magic)
 *   EBX = physical address of the multiboot info structure
 *
 * We land in 32-bit protected mode (multiboot spec), set up a minimal
 * 64-bit GDT, enable long mode (IA-32e), set up the stack, zero BSS,
 * and call kernel_main().
 *
 * References:
 *   https://www.gnu.org/software/grub/manual/multiboot2/multiboot.html
 *   Intel SDM Vol. 3A §9.8 — Initialising IA-32e Mode
 */

.intel_syntax noprefix
.code32
.section .text.boot, "ax"

/* ─── XEN PVH ELF Note ─────────────────────────────────────────────────── */
/* QEMU natively supports loading 64-bit ELFs if they contain a PVH Entry. */
.section .note.Xen, "a"
.align 4
    .long 4                    /* name size */
    .long 8                    /* desc size */
    .long 18                   /* type: XEN_ELFNOTE_PHYS32_ENTRY */
    .ascii "Xen\0"             /* name */
    .quad _start_x86           /* descriptor (64-bit encoded 32-bit entry) */

/* ─── Multiboot 2 Header ────────────────────────────────────────────────── */
.section .multiboot2_header, "a"
.align 8
multiboot2_header_start:
    .long 0xe85250d6                    /* magic */
    .long 0                             /* architecture: i386 (protected mode) */
    .long multiboot2_header_end - multiboot2_header_start
    /* checksum: -(magic + arch + length) */
    .long 0x100000000 - (0xe85250d6 + 0 + (multiboot2_header_end - multiboot2_header_start))

    /* Entry point tag */
    .align 8
    .short 3                            /* type: entry point */
    .short 0                            /* flags */
    .long 12                            /* size */
    .long _start_x86                    /* entry_addr */

    .align 8
    .short 0                            /* type: end tag */
    .short 0                            /* flags */
    .long 8                             /* size */
multiboot2_header_end:

/* ─── Entry point (32-bit protected mode) ──────────────────────────────── */
.section .text.boot, "ax"
.global _start_x86
_start_x86:
    /* Disable interrupts */
    cli

    /* Set up a temporary stack pointer in the BSS-adjacent area.
     * We'll switch to the linker-allocated stack once we're in 64-bit mode. */
    mov esp, offset _stack_top

    /* 1. Enable PAE (CR4.PAE) */
    mov eax, cr4
    or  eax, (1 << 5)
    mov cr4, eax

    /* 2. Load our minimal PML4 → PDPT → PD (identity-map first 1 GiB) */
    mov eax, offset pml4_table
    mov cr3, eax

    /* 3. Enable long mode via EFER.LME (MSR 0xC0000080) */
    mov ecx, 0xC0000080
    rdmsr
    or  eax, (1 << 8)   /* LME */
    wrmsr

    /* 4. Enable paging (CR0.PG) and protected mode (CR0.PE) */
    mov eax, cr0
    or  eax, (1 << 31) | (1 << 0)
    mov cr0, eax

    /* 5. Far-jump to 64-bit code segment to flush the pipeline */
    lgdt [gdt64_descriptor]
    ljmp 0x08, offset long_mode_start

/* ─── 64-bit GDT ────────────────────────────────────────────────────────── */
.align 16
gdt64:
    .quad 0x0000000000000000    /* 0x00: null descriptor */
    .quad 0x00AF9A000000FFFF    /* 0x08: 64-bit code (L=1, P=1, DPL=0) */
    .quad 0x00CF92000000FFFF    /* 0x10: 64-bit data (P=1, S=1, RW=1)  */
gdt64_end:

gdt64_descriptor:
    .short gdt64_end - gdt64 - 1
    .long  gdt64

/* ─── Minimal page tables (identity map 0–1 GiB) ───────────────────────── */
.align 4096
pml4_table:
    .long pdpt_table + 0x03     /* present + writable */
    .long 0
    .space 4096 - 16
pdpt_table:
    .long pd_table + 0x03
    .long 0
    .space 4096 - 16
pd_table:                       /* 512 × 2 MiB huge pages = 1 GiB */
    .set i, 0
    .rept 512
        .long (i * 0x200000) + 0x83   /* present + writable + huge */
        .long 0
        .set i, i + 1
    .endr

/* ─── Long mode (64-bit) ────────────────────────────────────────────────── */
.code64
long_mode_start:
    /* Reload segment registers with our 64-bit data descriptor */
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    xor ax, ax
    mov fs, ax
    mov gs, ax

    /* Set up the full linker-allocated stack */
    lea rsp, [rip + _stack_top]

    /* Zero the BSS section */
    lea rdi, [rip + __bss_start]
    lea rcx, [rip + __bss_end]
    sub rcx, rdi
    xor eax, eax
    rep stosb

    /* Jump to Rust kernel entry point */
    lea rax, [rip + kernel_main]
    call rax

    /* Should never return — halt */
.Lhalt_x86:
    hlt
    jmp .Lhalt_x86
