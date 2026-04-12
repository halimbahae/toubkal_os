// drivers/virtio_hal.rs - Hardware Abstraction Layer for virtio-drivers

use core::ptr::NonNull;
use virtio_drivers::{Hal, BufferDirection, PhysAddr, PAGE_SIZE};
use alloc::alloc::{alloc, dealloc, Layout};

pub struct VirtioHal;

unsafe impl Hal for VirtioHal {
    /// Allocates the given number of contiguous physical pages of DMA memory for VirtIO use.
    fn dma_alloc(pages: usize, _direction: BufferDirection) -> (PhysAddr, NonNull<u8>) {
        let size = pages * PAGE_SIZE;
        let layout = Layout::from_size_align(size, PAGE_SIZE).unwrap();
        
        // Since we have no MMU translation right now, Virtual == Physical.
        let ptr = unsafe { alloc(layout) };
        if ptr.is_null() {
            panic!("virtio_hal: DMA Allocation Failed!");
        }
        
        // Safety: Zero-initialize DMA memory and sync.
        unsafe { 
            core::ptr::write_bytes(ptr, 0, size); 
            #[cfg(target_arch = "aarch64")]
            core::arch::asm!("dsb sy");
            #[cfg(target_arch = "x86_64")]
            core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        }
        
        let paddr = ptr as usize;
        let vaddr = NonNull::new(ptr).unwrap();
        (paddr, vaddr)
    }

    /// Deallocates the given contiguous physical pages of DMA memory.
    unsafe fn dma_dealloc(paddr: PhysAddr, _vaddr: NonNull<u8>, pages: usize) -> i32 {
        let size = pages * PAGE_SIZE;
        let layout = Layout::from_size_align(size, PAGE_SIZE).unwrap();
        dealloc(paddr as *mut u8, layout);
        0
    }

    /// Converts a physical address used for DMA to a virtual address.
    unsafe fn mmio_phys_to_virt(paddr: PhysAddr, _size: usize) -> NonNull<u8> {
        NonNull::new(paddr as *mut u8).unwrap()
    }

    /// Converts a virtual address to a physical address.
    unsafe fn share(buffer: NonNull<[u8]>, _direction: BufferDirection) -> PhysAddr {
        let ptr = buffer.cast::<u8>().as_ptr();
        // Ensure data is written to RAM before the device reads it.
        #[cfg(target_arch = "aarch64")]
        unsafe { core::arch::asm!("dsb sy"); }
        #[cfg(target_arch = "x86_64")]
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);

        ptr as usize
    }

    /// Unshares a physical address.
    unsafe fn unshare(_paddr: PhysAddr, _buffer: NonNull<[u8]>, _direction: BufferDirection) {
        // Ensure CPU sees the data written by the device.
        #[cfg(target_arch = "aarch64")]
        unsafe { core::arch::asm!("dsb sy"); }
        #[cfg(target_arch = "x86_64")]
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
}
