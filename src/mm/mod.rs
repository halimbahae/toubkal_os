// mm/mod.rs - Memory Management Allocator

use linked_list_allocator::LockedHeap;
use core::alloc::Layout;

#[global_allocator]
static ALLOCATOR: LockedHeap = LockedHeap::empty();

extern "C" {
    static __heap_start: u8;
    static __heap_end: u8;
}

pub fn init() {
    let heap_start = core::ptr::addr_of!(__heap_start) as usize;
    let heap_end = core::ptr::addr_of!(__heap_end) as usize;
    let heap_size = heap_end - heap_start;

    {
        let mut allocator = ALLOCATOR.lock();
        unsafe {
            allocator.init(heap_start as *mut u8, heap_size);
        }
    }
}

// Handler for allocation failures
#[alloc_error_handler]
fn alloc_error_handler(layout: Layout) -> ! {
    crate::drivers::uart::print(crate::drivers::uart::color::RED);
    crate::drivers::uart::print("\n[ALLOC ERROR] Failed to allocate memory. Size: ");
    crate::drivers::uart::print_dec(layout.size() as u64);
    crate::drivers::uart::println(" bytes");
    crate::drivers::uart::print(crate::drivers::uart::color::RESET);
    loop {
        crate::arch::wait_for_interrupt();
    }
}

// Provide a way to get memory info
pub fn get_free_memory() -> usize {
    ALLOCATOR.lock().free()
}

pub fn get_total_memory() -> usize {
    let heap_start = core::ptr::addr_of!(__heap_start) as usize;
    let heap_end = core::ptr::addr_of!(__heap_end) as usize;
    heap_end - heap_start
}
