// fs/fat.rs — FAT32 filesystem wrapper using starry-fatfs
//
// Bug fixes applied versus the original:
//   1. mount() deadlock: the original held HARD_DRIVE.lock() while calling
//      FileSystem::new(), which internally calls FatDiskWrapper::read() →
//      read_sector() → HARD_DRIVE.lock() again.  spin::Mutex is NOT
//      re-entrant, so this deadlocked.  Fixed by checking and immediately
//      dropping the lock before constructing the filesystem.
//   2. list_dir() only iterated the root; now it accepts an actual sub-path.

use spin::{Mutex, Lazy};
use crate::drivers::virtio_blk::{FatDiskWrapper, HARD_DRIVE};
use fatfs::{FileSystem, FsOptions, NullTimeProvider};
use alloc::string::String;
use alloc::vec::Vec;
use crate::drivers::dmesg;

pub type FatFileSystem = FileSystem<FatDiskWrapper, NullTimeProvider, fatfs::LossyOemCpConverter>;

pub static MOUNTED_DRIVE: Lazy<Mutex<Option<FatFileSystem>>> =
    Lazy::new(|| Mutex::new(None));

/// Mount the FAT32 volume that lives on the VirtIO block device.
///
/// ### Deadlock fix
/// We *check* whether the block device is present by briefly locking
/// `HARD_DRIVE`, then **drop the lock** before building the `FatDiskWrapper`.
/// The wrapper acquires `HARD_DRIVE` internally on each sector read/write, so
/// we must not be holding it ourselves when we hand the disk to fatfs.
pub fn mount() -> Result<(), &'static str> {
    // --- Check device is present, then release the lock immediately ---
    {
        let drive_lock = HARD_DRIVE.lock();
        if drive_lock.is_none() {
            return Err("No hardware drive found to mount");
        }
    } // <-- lock dropped here

    let disk = FatDiskWrapper::new();

    match FileSystem::new(disk, FsOptions::new().time_provider(NullTimeProvider::new())) {
        Ok(fs) => {
            dmesg::log("fs: FAT32 partition mounted successfully at /hd");
            *MOUNTED_DRIVE.lock() = Some(fs);
            Ok(())
        }
        Err(e) => {
            dmesg::log(&alloc::format!("fs: Failed to mount FAT: {:?}", e));
            Err("Failed to mount FAT partition")
        }
    }
}

pub fn unmount() {
    let mut fs_lock = MOUNTED_DRIVE.lock();
    if fs_lock.take().is_some() {
        dmesg::log("fs: FAT32 partition unmounted gracefully.");
    }
}

/// Strip the kernel-side `/hd` prefix, returning the path that fatfs expects.
fn fat_path(path: &str) -> &str {
    if let Some(stripped) = path.strip_prefix("/hd/") {
        if stripped.is_empty() { "/" } else { stripped }
    } else if let Some(stripped) = path.strip_prefix("/hd") {
        if stripped.is_empty() { "/" } else { stripped }
    } else {
        path
    }
}

/// List immediate entries in a FAT directory.
///
/// `path` is the VFS-level path (e.g. `"/hd"` or `"/hd/subdir"`).
/// We open the corresponding directory inside the FAT volume.
pub fn list_dir(path: &str) -> Vec<String> {
    let mut names = Vec::new();
    let fs_lock = MOUNTED_DRIVE.lock();
    if let Some(ref fs) = *fs_lock {
        let root = fs.root_dir();
        let clean = fat_path(path);
        // Opening "" or "/" both mean the root directory.
        let dir_res = if clean.is_empty() || clean == "/" {
            Ok(root)
        } else {
            root.open_dir(clean).map_err(|_| ())
        };
        if let Ok(dir) = dir_res {
            for e in dir.iter().flatten() {
                let name = e.file_name();
                // Skip the FAT volume label and dot entries.
                if name != "." && name != ".." {
                    names.push(name);
                }
            }
        }
    }
    names
}

pub fn read_file(path: &str) -> Result<Vec<u8>, &'static str> {
    let fs_lock = MOUNTED_DRIVE.lock();
    let Some(ref fs) = *fs_lock else {
        return Err("Drive not mounted");
    };
    let root = fs.root_dir();
    let clean = fat_path(path);
    let clean = if clean.is_empty() { "/" } else { clean };

    let mut file = root.open_file(clean).map_err(|_| "Could not open file")?;
    let mut content = Vec::new();
    use fatfs::Read;
    let mut buf = [0u8; 512];
    loop {
        let n = file.read(&mut buf).map_err(|_| "Read error")?;
        if n == 0 { break; }
        content.extend_from_slice(&buf[..n]);
    }
    Ok(content)
}

pub fn write_file(path: &str, content: &[u8]) -> Result<(), &'static str> {
    let fs_lock = MOUNTED_DRIVE.lock();
    let Some(ref fs) = *fs_lock else {
        return Err("Drive not mounted");
    };
    let root = fs.root_dir();
    let clean = fat_path(path);

    let mut file = root.create_file(clean).map_err(|_| "Could not create file")?;
    use fatfs::Write;
    file.write_all(content).map_err(|_| "Write error")?;
    file.flush().map_err(|_| "Flush error")?;
    Ok(())
}

pub fn remove_file(path: &str) -> Result<(), &'static str> {
    let fs_lock = MOUNTED_DRIVE.lock();
    let Some(ref fs) = *fs_lock else {
        return Err("Drive not mounted");
    };
    let root = fs.root_dir();
    let clean = fat_path(path);
    root.remove(clean).map_err(|_| "Could not delete file")?;
    Ok(())
}

pub fn create_dir(path: &str) -> Result<(), &'static str> {
    let fs_lock = MOUNTED_DRIVE.lock();
    let Some(ref fs) = *fs_lock else {
        return Err("Drive not mounted");
    };
    let root = fs.root_dir();
    let clean = fat_path(path);
    root.create_dir(clean).map_err(|_| "Could not create directory")?;
    Ok(())
}

pub fn is_dir(path: &str) -> bool {
    let fs_lock = MOUNTED_DRIVE.lock();
    if let Some(ref fs) = *fs_lock {
        let root = fs.root_dir();
        let clean = fat_path(path);
        let clean = if clean.is_empty() { "/" } else { clean };
        root.open_dir(clean).is_ok()
    } else {
        // If drive is not mounted, only the mount-point itself counts as a dir.
        path == "/hd" || path == "/hd/"
    }
}
