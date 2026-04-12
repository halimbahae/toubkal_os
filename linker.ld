ENTRY(_start)

SECTIONS {
    . = 0x40080000;

    /* Boot stub must be the very first thing in the binary. */
    .text.boot : {
        KEEP(*(.text.boot))
    }

    .text : {
        *(.text .text.*)
    }

    .rodata : {
        *(.rodata .rodata.*)
    }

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

    /* 64 KB stack immediately after BSS. Grows downward — SP starts at top. */
    . = ALIGN(16);
    _stack_bottom = .;
    . += 0x10000;
    _stack_top = .;

    /* 256 MB Heap immediately after stack, Page Aligned */
    . = ALIGN(4096);
    __heap_start = .;
    . += 0x10000000;
    __heap_end = .;

    /DISCARD/ : {
        *(.eh_frame)
        *(.note .note.*)
    }
}
