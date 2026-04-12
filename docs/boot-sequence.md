# ToubkalOS Boot Sequence

1. **Bootloader & Real Mode**: System bootstraps. QEMU loads the binary (`boot.s` for AArch64 or `boot_x86_64.s` via multiboot for x86_64).
2. **Context Setup**: The architecture specific assembly sets up the stack pointer, zeroes the `.bss` section, and jumps to `kernel_main`.
3. **Hardware Init**: `kernel_main` enables the PL011/COM1 UART driver, providing immediate panic-handler safety and `serial.log` capability.
4. **Memory Management**: The `__heap_start` bounds are resolved, and the `Linked_List_Allocator` is instantiated, providing `alloc` crate capabilities.
5. **Filesystem Readiness**: The VFS memory structure is built, mapping core structural directories.
6. **Hardware Detection**: The VirtIO MMIO bus is scanned. Detected drivers (Net, Block, Input, GPU) are loaded dynamically.
7. **Storage Mount**: The block device partition table is parsed. If a valid FAT32 root exists, it is mounted at `/hd`.
8. **Task Scheduling**: The interactive Shell loop runs as Task 0 while the network and background maintenance routines run asynchronously across other tasks.
