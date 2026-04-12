# ToubkalOS Architecture

ToubkalOS is a micro-kernel-like operating system written in `no_std` Rust. It is built to be modular, asynchronous, and hardware-independent.

## Core Abstractions

1. **Architecture Layer (`src/arch`)**: Abstracts multi-architecture support (AArch64 and x86_64) by providing universal primitives for `context_switch`, `monotonic_ms`, and `wait_for_interrupt`.
2. **Memory Management (`src/mm`)**: Provides a `linked_list_allocator` as the global `ALLOCATOR` across the configurable heap space.
3. **VirtIO Subsystem (`src/drivers/virtio*`)**: Device drivers strictly target VirtIO MMIO to be fully portable across any environment conforming to VirtIO specs.
4. **VFS and Persistent Storage (`src/fs`)**: Dual-dispatch system mapping `/` to a memory filesystem and `/hd` to the VirtIO block device loaded with `fatfs`.
5. **Scheduler (`src/process/mod.rs`)**: A cooperative scheduler yielding execution via an architecture-specific Context.

## Component Overview
```mermaid
graph TD;
    Shell(Interactive Shell) --> CoreKernel;
    NetworkTask(Background Net Poll) --> CoreKernel;
    CoreKernel[Process Scheduler] --> Arch[arch module];
    CoreKernel --> VFS[Virtual File System];
    VFS --> FAT32[fatfs on virtio-blk];
    VFS --> MemFS[In-Memory Initfs];
    CoreKernel --> Network[smoltcp];
    Network --> VirtIONet[virtio-net];
    GUI[xtoubkal Window Manager] --> VirtIOGPU[virtio-gpu];
```
