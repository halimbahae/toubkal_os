// arch/x86_64/idt.rs — x86_64 Interrupt Descriptor Table

use core::mem::size_of;

#[repr(C, packed)]
#[derive(Copy, Clone)]
struct IdtEntry {
    offset_low: u16,
    selector:   u16,
    ist:        u8,
    type_attr:  u8,
    offset_mid: u16,
    offset_high: u32,
    zero:       u32,
}

impl IdtEntry {
    pub const fn new(handler: usize, selector: u16) -> Self {
        Self {
            offset_low:  (handler & 0xFFFF) as u16,
            selector,
            ist:         0,
            type_attr:   0x8E, // Present, Ring 0, Interrupt Gate
            offset_mid:  ((handler >> 16) & 0xFFFF) as u16,
            offset_high: (handler >> 32) as u32,
            zero:        0,
        }
    }
}

#[repr(C, packed)]
struct IdtPtr {
    limit: u16,
    base:  u64,
}

static mut IDT: [IdtEntry; 256] = [IdtEntry::new(0, 0); 256];

extern "C" {
    fn irq0_handler();
    fn isr_default();
}

pub fn init() {
    unsafe {
        for i in 0..256 {
            IDT[i] = IdtEntry::new(isr_default as *const () as usize, 0x8); // Code segment 0x8
        }
        
        // IRQ 0 = Vector 0x20
        IDT[0x20] = IdtEntry::new(irq0_handler as *const () as usize, 0x8);

        let ptr = IdtPtr {
            limit: (size_of::<[IdtEntry; 256]>() - 1) as u16,
            base:  &raw const IDT as u64,
        };

        core::arch::asm!("lidt [{}]", in(reg) &ptr, options(readonly, nostack, preserves_flags));
        
        // Remap PIC
        remap_pic();
        
        // Configure PIT (100 Hz)
        init_pit(100);
    }
}

unsafe fn remap_pic() {
    use core::arch::asm;
    
    // Master PIC
    asm!("out 0x20, al", in("al") 0x11u8); // ICW1
    asm!("out 0x21, al", in("al") 0x20u8); // ICW2 (offset)
    asm!("out 0x21, al", in("al") 0x04u8); // ICW3
    asm!("out 0x21, al", in("al") 0x01u8); // ICW4
    
    // Slave PIC
    asm!("out 0xA0, al", in("al") 0x11u8); 
    asm!("out 0xA1, al", in("al") 0x28u8); 
    asm!("out 0xA1, al", in("al") 0x02u8); 
    asm!("out 0xA1, al", in("al") 0x01u8);
    
    // Unmask all IRQs for now
    asm!("out 0x21, al", in("al") 0xFEu8); // Mask Master (Unmask Timer only)
    asm!("out 0xA1, al", in("al") 0xFFu8); // Mask Slave
}

unsafe fn init_pit(hz: u32) {
    let divisor = 1193182 / hz;
    core::arch::asm!("out 0x43, al", in("al") 0x36u8);
    core::arch::asm!("out 0x40, al", in("al") (divisor & 0xFF) as u8);
    core::arch::asm!("out 0x40, al", in("al") ((divisor >> 8) & 0xFF) as u8);
}
