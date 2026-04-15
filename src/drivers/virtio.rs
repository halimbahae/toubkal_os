// drivers/virtio.rs - VirtIO MMIO Probing and Shared Utilities

use super::dmesg;
use alloc::vec::Vec;
use spin::{Mutex, Lazy};
use core::ptr::NonNull;
use virtio_drivers::transport::mmio::VirtIOHeader;

/// Convert a raw MMIO base address into a `NonNull<VirtIOHeader>`.
///
/// Returns `None` and logs a dmesg message if `base_ptr` is zero, so each
/// driver can do a single `match` / `?` instead of repeating the same
/// null-check block.
pub fn header_from_ptr(base_ptr: usize, driver: &str) -> Option<NonNull<VirtIOHeader>> {
    match NonNull::new(base_ptr as *mut VirtIOHeader) {
        Some(h) => Some(h),
        None => {
            dmesg::log(&alloc::format!("{}: null base address, skipping.", driver));
            None
        }
    }
}

// To store detected devices for `ifconfig` output
#[derive(Debug, Clone)]
pub struct VirtIODevice {
    pub _address: usize,
    pub device_id: u32,
    pub _version: u32,
    pub _name: &'static str,
}

pub static DETECTED_DEVICES: Lazy<Mutex<Vec<VirtIODevice>>> = Lazy::new(|| Mutex::new(Vec::new()));

const VIRTIO_MMIO_BASE: usize = 0x0A00_0000;
const VIRTIO_MMIO_SIZE: usize = 0x200;
const VIRTIO_MAX_DEVICES: usize = 32; // Limit to 32 for QEMU 'virt' board safety

pub fn probe() {
    dmesg::log("virtio: Starting hardware discovery [0x0A00_0000 -> 0x0A00_3FFF]");

    let mut found_any = false;

    for i in 0..VIRTIO_MAX_DEVICES {
        let base_ptr = VIRTIO_MMIO_BASE + (i * VIRTIO_MMIO_SIZE);
        
        // Use volatile reads for all registers
        let magic = unsafe { core::ptr::read_volatile(base_ptr as *const u32) };
        if magic != 0x74726976 { // "virt"
            continue;
        }

        let device_id = unsafe { core::ptr::read_volatile((base_ptr + 0x08) as *const u32) };
        if device_id == 0 {
            continue;
        }

        found_any = true;

        let name = match device_id {
            1 => "Network",
            2 => "Block",
            16 => "GPU",
            18 => "Input (Kbd/Tablet)",
            _ => "Unknown",
        };

        dmesg::log(&alloc::format!("virtio: Slot {:02} type {:<10} at 0x{:08X}", i, name, base_ptr));

        // Attempt initialization based on type
        match device_id {
            1 => crate::drivers::virtio_net::initialize_net_device(base_ptr),
            2 => crate::drivers::virtio_blk::initialize_blk_device(base_ptr),
            16 => crate::drivers::virtio_gpu::initialize_gpu_device(base_ptr),
            18 => crate::drivers::virtio_input::initialize_input_device(base_ptr),
            _ => {}
        }

        // Store detection
        let version = unsafe { core::ptr::read_volatile((base_ptr + 0x04) as *const u32) };
        DETECTED_DEVICES.lock().push(VirtIODevice {
            _address: base_ptr,
            device_id,
           _version: version,
           _name: name,
        });
    }

    if !found_any {
        dmesg::log("virtio: CRITICAL - No devices found on MMIO bus.");
    } else {
        dmesg::log("virtio: Hardware discovery complete.");
    }
}
