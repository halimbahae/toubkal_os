// drivers/virtio_blk.rs — VirtIO Block Device Driver
//
// Bug fixes applied:
//   1. FatDiskWrapper::read() previously only read within one 512-byte sector;
//      any request crossing a sector boundary silently truncated the data.
//      Fixed with a loop that issues multiple sector reads until `buf` is full
//      or EOF is reached.
//   2. Same loop-based fix applied to FatDiskWrapper::write().

use spin::{Mutex, Lazy};
use core::sync::atomic::{fence, Ordering};
use virtio_drivers::{
    device::blk::{VirtIOBlk, SECTOR_SIZE},
    transport::mmio::{MmioTransport, VirtIOHeader},
    Hal, BufferDirection, PhysAddr,
};
use core::ptr::NonNull;
use crate::drivers::virtio_hal::VirtioHal;
use super::dmesg;

/// Aligned buffer for DMA sector I/O to avoid stack/heap alignment issues on AArch64.
/// We store (Physical Address, Virtual Address) as usize to ensure thread-safety (Send/Sync).
static SECTOR_BUFFER: Lazy<Mutex<(PhysAddr, usize)>> = Lazy::new(|| {
    let (paddr, vaddr) = VirtioHal::dma_alloc(1, BufferDirection::Both);
    Mutex::new((paddr, vaddr.as_ptr() as usize))
});

pub static HARD_DRIVE: Lazy<Mutex<Option<VirtIOBlk<VirtioHal, MmioTransport>>>> =
    Lazy::new(|| Mutex::new(None));

pub fn initialize_blk_device(base_ptr: usize) {
    let header = match NonNull::new(base_ptr as *mut VirtIOHeader) {
        Some(h) => h,
        None => {
            dmesg::log("virtio_blk: Invalid base address (null pointer), skipping.");
            return;
        }
    };

    let transport = match unsafe { MmioTransport::new(header) } {
        Ok(t) => t,
        Err(e) => {
            dmesg::log(&alloc::format!("virtio_blk: Failed to init transport: {:?}", e));
            return;
        }
    };

    let blk = match VirtIOBlk::<VirtioHal, _>::new(transport) {
        Ok(b) => b,
        Err(e) => {
            dmesg::log(&alloc::format!("virtio_blk: Failed to map block device: {:?}", e));
            return;
        }
    };

    dmesg::log(&alloc::format!(
        "virtio_blk: Block device ready. Capacity: {} sectors ({} MiB)",
        blk.capacity(),
        (blk.capacity() * SECTOR_SIZE as u64) / 1024 / 1024,
    ));

    *HARD_DRIVE.lock() = Some(blk);
}

/// Read exactly `buffer.len()` bytes from the block device starting at
/// `block_id * SECTOR_SIZE`.  `buffer` MUST be a multiple of `SECTOR_SIZE`.
pub fn read_sector(block_id: usize, buffer: &mut [u8]) -> Result<(), &'static str> {
    let mut drive_lock = HARD_DRIVE.lock();
    if let Some(ref mut drive) = *drive_lock {
        drive.read_blocks(block_id, buffer).map_err(|_| {
            "virtio_blk: read_blocks failed"
        })
    } else {
        Err("virtio_blk: no block device present")
    }
}

/// Write `buffer` to the block device starting at `block_id * SECTOR_SIZE`.
/// `buffer` MUST be a multiple of `SECTOR_SIZE`.
pub fn write_sector(block_id: usize, buffer: &[u8]) -> Result<(), &'static str> {
    let mut drive_lock = HARD_DRIVE.lock();
    if let Some(ref mut drive) = *drive_lock {
        drive.write_blocks(block_id, buffer).map_err(|_| {
            "virtio_blk: write_blocks failed"
        })
    } else {
        Err("virtio_blk: no block device present")
    }
}

// ── fatfs integration ────────────────────────────────────────────────────────

/// A cursor-based wrapper around the block device that implements the fatfs
/// `Read`, `Write`, and `Seek` traits.
///
/// ### Sector-spanning fix
/// The original implementation issued exactly ONE sector read per `read()`
/// call, which means any fatfs request larger than the remaining bytes in the
/// current sector would be silently truncated.  The fixed version loops until
/// `buf` is fully satisfied (or the device signals EOF).
pub struct FatDiskWrapper {
    pub cursor: u64,
}

impl FatDiskWrapper {
    pub fn new() -> Self {
        Self { cursor: 0 }
    }
}

impl fatfs::IoBase for FatDiskWrapper {
    type Error = ();
}

impl fatfs::Read for FatDiskWrapper {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
        let mut total_read = 0usize;
        
        let buffer_lock = SECTOR_BUFFER.lock();
        let (_paddr, vaddr_ptr) = *buffer_lock;
        let sector_buf = unsafe { core::slice::from_raw_parts_mut(vaddr_ptr as *mut u8, SECTOR_SIZE) };

        while total_read < buf.len() {
            let sector  = (self.cursor / SECTOR_SIZE as u64) as usize;
            let offset  = (self.cursor % SECTOR_SIZE as u64) as usize;
            let remain  = SECTOR_SIZE - offset;
            let need    = buf.len() - total_read;
            let to_copy = remain.min(need);

            fence(Ordering::SeqCst);
            read_sector(sector, sector_buf).map_err(|_| ())?;
            fence(Ordering::SeqCst);
            
            buf[total_read..total_read + to_copy]
                .copy_from_slice(&sector_buf[offset..offset + to_copy]);

            total_read   += to_copy;
            self.cursor  += to_copy as u64;
        }

        Ok(total_read)
    }
}

impl fatfs::Write for FatDiskWrapper {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Self::Error> {
        let mut total_written = 0usize;
        
        let buffer_lock = SECTOR_BUFFER.lock();
        let (_paddr, vaddr_ptr) = *buffer_lock;
        let sector_buf = unsafe { core::slice::from_raw_parts_mut(vaddr_ptr as *mut u8, SECTOR_SIZE) };

        while total_written < buf.len() {
            let sector  = (self.cursor / SECTOR_SIZE as u64) as usize;
            let offset  = (self.cursor % SECTOR_SIZE as u64) as usize;
            let remain  = SECTOR_SIZE - offset;
            let need    = buf.len() - total_written;
            let to_copy = remain.min(need);

            // Read-modify-write for partial sector writes.
            if to_copy < SECTOR_SIZE {
                fence(Ordering::SeqCst);
                read_sector(sector, sector_buf).map_err(|_| ())?;
                fence(Ordering::SeqCst);
            }

            sector_buf[offset..offset + to_copy]
                .copy_from_slice(&buf[total_written..total_written + to_copy]);

            fence(Ordering::SeqCst);
            write_sector(sector, sector_buf).map_err(|_| ())?;
            fence(Ordering::SeqCst);

            total_written += to_copy;
            self.cursor   += to_copy as u64;
        }

        Ok(total_written)
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        Ok(()) // VirtIO block is synchronous; no flush needed.
    }
}

impl fatfs::Seek for FatDiskWrapper {
    fn seek(&mut self, pos: fatfs::SeekFrom) -> Result<u64, Self::Error> {
        let new_cursor = match pos {
            fatfs::SeekFrom::Start(p) => p as i64,
            fatfs::SeekFrom::Current(p) => self.cursor as i64 + p,
            fatfs::SeekFrom::End(p) => {
                let cap = {
                    let drive_lock = HARD_DRIVE.lock();
                    drive_lock
                        .as_ref()
                        .map(|d| d.capacity() * SECTOR_SIZE as u64)
                        .unwrap_or(0) as i64
                };
                cap + p
            }
        };

        if new_cursor < 0 {
            return Err(());
        }
        self.cursor = new_cursor as u64;
        Ok(self.cursor)
    }
}
