// drivers/virtio_net.rs - VirtIO Network Device Initialization

use spin::{Mutex, Lazy};
use virtio_drivers::{
    device::net::VirtIONet,
    transport::mmio::{MmioTransport, VirtIOHeader},
};
use core::ptr::NonNull;
use super::dmesg;
use crate::drivers::virtio_hal::VirtioHal;

// Global wrapper around the Virtio-Net device that smoltcp will use
pub static NETWORK_INTERFACE: Lazy<Mutex<Option<VirtIONet<VirtioHal, MmioTransport, 64>>>> = 
    Lazy::new(|| Mutex::new(None));

pub fn initialize_net_device(base_ptr: usize) {
    let header = match NonNull::new(base_ptr as *mut VirtIOHeader) {
        Some(h) => h,
        None => {
            dmesg::log("virtio_net: Invalid base address (null pointer), skipping.");
            return;
        }
    };
    
    // Create the transport
    let status_ptr = base_ptr.wrapping_add(0x70) as *mut u32;
    unsafe { status_ptr.write_volatile(0); } // Reset before probing

    let transport = match unsafe { MmioTransport::new(header) } {
        Ok(t) => t,
        Err(e) => {
            dmesg::log(&alloc::format!("virtio_net: Failed to initialize MMIO transport: {:?}", e));
            return;
        }
    };

    // Instantiate the VirtIO Network device natively using our Hal
    // Using MTU 1514 and 64 descriptors (Stable profile)
    let net_device = match VirtIONet::<VirtioHal, _, 64>::new(transport, 1514) {
        Ok(d) => d,
        Err(e) => {
            dmesg::log(&alloc::format!("virtio_net: Failed to initialize device: {:?}", e));
            return;
        }
    };

    let mac = net_device.mac_address();
    dmesg::log(&alloc::format!("virtio_net: NIC Initialized successfully. MAC: {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
        mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]));

    // Store in global
    *NETWORK_INTERFACE.lock() = Some(net_device);
}
