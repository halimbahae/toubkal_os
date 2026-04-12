// drivers/mod.rs — Hardware drivers and abstraction layer
//
// All unsafe MMIO access is contained here.
// Higher layers only call safe public functions.

pub mod gic;
pub mod uart;
pub mod dmesg;
pub mod virtio;
pub mod virtio_hal;
pub mod virtio_net;
pub mod virtio_blk;
pub mod virtio_gpu;
pub mod virtio_input;
