// drivers/virtio_input.rs - VirtIO Input Driver (Mouse/Keyboard)

use spin::{Mutex, Lazy};
use virtio_drivers::{
    device::input::VirtIOInput,
    transport::mmio::{MmioTransport, VirtIOHeader},
};
use core::ptr::NonNull;
use crate::drivers::virtio_hal::VirtioHal;
use super::dmesg;

pub type InputDevice = (VirtIOInput<VirtioHal, MmioTransport>, usize);
pub static INPUT_DEVICES: Lazy<Mutex<[Option<InputDevice>; 4]>> = 
    Lazy::new(|| Mutex::new([None, None, None, None]));

pub fn initialize_input_device(base_ptr: usize) {
    let header = match NonNull::new(base_ptr as *mut VirtIOHeader) {
        Some(h) => h,
        None => {
            dmesg::log("virtio_input: Invalid base address (null pointer), skipping.");
            return;
        }
    };
    
    let transport = match unsafe { MmioTransport::new(header) } {
        Ok(t) => t,
        Err(e) => {
            dmesg::log(&alloc::format!("virtio_input: [0x{:X}] Transport failed: {:?}", base_ptr, e));
            return;
        }
    };

    match VirtIOInput::<VirtioHal, _>::new(transport) {
        Ok(input) => {
            dmesg::log(&alloc::format!("virtio_input: [0x{:X}] Device ready.", base_ptr));
            let mut devices = INPUT_DEVICES.lock();
            for slot in devices.iter_mut() {
                if slot.is_none() {
                    *slot = Some((input, base_ptr));
                    return;
                }
            }
            dmesg::log("virtio_input: CRITICAL - Input registry full!");
        }
        Err(e) => {
            dmesg::log(&alloc::format!("virtio_input: [0x{:X}] Init failed: {:?}", base_ptr, e));
        }
    };
}

pub static MOUSE_STATE: Mutex<(i32, i32, bool)> = Mutex::new((512, 384, false));

pub fn poll_mouse() -> Option<(i32, i32, bool)> {
    let mut state_lock = MOUSE_STATE.lock();
    let mut changed = false;
    
    let mut devices = INPUT_DEVICES.lock();
    for (device, _) in devices.iter_mut().flatten() {
        while let Some(event) = device.pop_pending_event() {
            match event.event_type {
                0 if event.code == 0 => { // EV_SYN
                    changed = true;
                }
                1 if event.code == 272 => { // EV_KEY -> BTN_LEFT
                    state_lock.2 = event.value != 0;
                    changed = true;
                }
                2 => { // EV_REL
                    if event.code == 0 { 
                        state_lock.0 += event.value as i32; 
                        changed = true;
                    } else if event.code == 1 { 
                        state_lock.1 += event.value as i32;
                        changed = true;
                    }
                }
                3 => { // EV_ABS
                    if event.code == 0 { 
                        state_lock.0 = ((event.value as i32) * 1024) >> 15;
                        changed = true;
                    } else if event.code == 1 { 
                        state_lock.1 = ((event.value as i32) * 768) >> 15;
                        changed = true;
                    }
                }
                _ => {}
            }
        }
    }

    state_lock.0 = state_lock.0.clamp(0, 1023);
    state_lock.1 = state_lock.1.clamp(0, 767);

    if changed {
        Some(*state_lock)
    } else {
        None
    }
}
