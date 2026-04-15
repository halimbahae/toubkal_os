// drivers/virtio_gpu.rs - VirtIO Graphics Driver

use spin::{Mutex, Lazy};
use virtio_drivers::{
    device::gpu::VirtIOGpu,
    transport::mmio::{MmioTransport, VirtIOHeader},
};
use core::ptr::NonNull;
use crate::drivers::virtio_hal::VirtioHal;
use super::dmesg;

// Global lock around the GPU
pub static GPU: Lazy<Mutex<Option<VirtIOGpu<VirtioHal, MmioTransport>>>> = 
    Lazy::new(|| Mutex::new(None));

pub fn initialize_gpu_device(base_ptr: usize) {
    let header = match NonNull::new(base_ptr as *mut VirtIOHeader) {
        Some(h) => h,
        None => {
            dmesg::log("virtio_gpu: Invalid base address (null pointer), skipping.");
            return;
        }
    };
    
    let transport = match unsafe { MmioTransport::new(header) } {
        Ok(t) => t,
        Err(e) => {
            dmesg::log(&alloc::format!("virtio_gpu: Failed to init transport: {:?}", e));
            return;
        }
    };

    let mut gpu = match VirtIOGpu::<VirtioHal, _>::new(transport) {
        Ok(g) => g,
        Err(e) => {
            dmesg::log(&alloc::format!("virtio_gpu: Failed to map GPU: {:?}", e));
            return;
        }
    };

    // The VirtIOGpu initialized! We get the display info.
    match gpu.resolution() {
        Ok((width, height)) => {
            dmesg::log(&alloc::format!("virtio_gpu: GPU Activated. Screen resolution: {}x{}", width, height));
            // We do NOT call setup_framebuffer here. We will call it exactly once in gui::launch_desktop
            // so we can capture the &mut [u8] slice safely!
        }
        Err(e) => {
            dmesg::log(&alloc::format!("virtio_gpu: Failed to get resolution: {:?}", e));
            return;
        }
    }

    *GPU.lock() = Some(gpu);
}
