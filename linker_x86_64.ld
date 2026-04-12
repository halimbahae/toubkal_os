/* linker_x86_64.ld — Linker script for ToubkalOS on x86_64 (QEMU/multiboot2)
 *
 * QEMU loads the multiboot2 kernel ELF at 1 MiB. The boot stub is placed
 * first, followed by the standard sections.  We allocate a 64 KB stack and
 * a 32 MB heap immediately after BSS.
 *
 * Layout:
 *   0x0010_0000  .text.boot   (multiboot2 header + early setup)
 *   ...          .text        (kernel code)
 *   ...          .rodata
 *   ...          .data
 *   ...          .bss
 *   aligned      stack (64 KB, grows down)
 *   aligned      heap  (32 MB)
 */

ENTRY(_start_x86)

SECTIONS {
    . = 0x100000;   /* 1 MiB — below BIOS reserved area */

    /* Boot stub must be the very first thing so the multiboot signatures are
     * within the first 32 KB that the bootloader scans. */
    .text.boot : {
        KEEP(*(.multiboot2_header))
        KEEP(*(.text.boot))
    }

    .text : {
        *(.text .text.*)
    }

    .rodata : {
        *(.rodata .rodata.*)
    }

    . = ALIGN(8);
    .data : {
        *(.data .data.*)
    }

    . = ALIGN(8);
    __bss_start = .;
    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    }
    . = ALIGN(8);
    __bss_end = .;

    /* 64 KB stack — SP starts at the top */
    . = ALIGN(16);
    _stack_bottom = .;
    . += 0x10000;   /* 64 KiB */
    _stack_top = .;

    /* 32 MB heap */
    . = ALIGN(16);
    __heap_start = .;
    . += 0x2000000; /* 32 MiB */
    __heap_end = .;

    /DISCARD/ : {
        *(.eh_frame)
    }
}
