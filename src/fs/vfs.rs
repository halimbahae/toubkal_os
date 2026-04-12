// fs/vfs.rs — Dynamic in-memory Virtual Filesystem
// Uses heap allocations to store files and directories.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use spin::{Mutex, Lazy};

// The global filesystem storage.
// Maps absolute paths (e.g., "/welcome.txt", "/home") to FileNode structs.
pub static FS: Lazy<Mutex<BTreeMap<String, FileNode>>> = Lazy::new(|| {
    Mutex::new(BTreeMap::new())
});

pub struct FileNode {
    pub is_dir: bool,
    pub content: Vec<u8>,
}

pub fn init() {
    let mut fs = FS.lock();
    
    // Add default directories
    fs.insert("/".to_string(), FileNode { is_dir: true, content: Vec::new() });
    fs.insert("/bin".to_string(), FileNode { is_dir: true, content: Vec::new() });
    fs.insert("/etc".to_string(), FileNode { is_dir: true, content: Vec::new() });
    fs.insert("/home".to_string(), FileNode { is_dir: true, content: Vec::new() });
    fs.insert("/home/toubkal".to_string(), FileNode { is_dir: true, content: Vec::new() });

    // Add default files
    fs.insert("/bin/sh".to_string(), FileNode { is_dir: false, content: b"ToubkalOS Shell v1.0\nType 'help' for commands.\n".to_vec() });
    fs.insert("/etc/passwd".to_string(), FileNode { is_dir: false, content: b"root:x:0:0::/root:/bin/sh\ntoubkal:x:1000:1000::/home/toubkal:/bin/sh\n".to_vec() });
    fs.insert("/etc/hostname".to_string(), FileNode { is_dir: false, content: b"toubkalos\n".to_vec() });
    
    let welcome_msg = b"========================================\n       Welcome to ToubkalOS v1.0\n========================================\n\nThe sovereign operating system.\n\n";
    fs.insert("/welcome.txt".to_string(), FileNode { is_dir: false, content: welcome_msg.to_vec() });
}

pub fn is_dir(path: &str) -> bool {
    if path.starts_with("/hd") {
        return super::fat::is_dir(path);
    }
    let fs = FS.lock();
    if let Some(node) = fs.get(path) {
        node.is_dir
    } else {
        false
    }
}

pub fn file_exists(path: &str) -> bool {
    if path.starts_with("/hd/") {
        return super::fat::read_file(path).is_ok();
    }
    let fs = FS.lock();
    fs.contains_key(path)
}

pub fn get_file_content(path: &str) -> Option<Vec<u8>> {
    if path.starts_with("/hd/") {
        return super::fat::read_file(path).ok();
    }
    let fs = FS.lock();
    if let Some(node) = fs.get(path) {
        if !node.is_dir {
            return Some(node.content.clone());
        }
    }
    None
}

pub fn create_file(path: &str, content: Vec<u8>) {
    if path.starts_with("/hd/") {
        let _ = super::fat::write_file(path, &content);
        return;
    }
    let mut fs = FS.lock();
    fs.insert(path.to_string(), FileNode { is_dir: false, content });
}

pub fn create_dir(path: &str) {
    if path.starts_with("/hd/") {
        let _ = super::fat::create_dir(path);
        return;
    }
    let mut fs = FS.lock();
    fs.insert(path.to_string(), FileNode { is_dir: true, content: Vec::new() });
}

pub fn delete_file(path: &str) -> bool {
    if path.starts_with("/hd/") {
        return super::fat::remove_file(path).is_ok();
    }
    if path == "/" || path == "/bin" || path == "/etc" || path == "/home" {
        return false; // protect system dirs
    }
    let mut fs = FS.lock();
    fs.remove(path).is_some()
}

/// List immediate children of `path`, writing names via callback.
pub fn list_children(path: &str, mut cb: impl FnMut(&str)) {
    // 1. If listing /hd root
    if path == "/hd" || path == "/hd/" {
        let names = super::fat::list_dir("/");
        for name in names {
            cb(&name);
        }
        return;
    }

    // 2. If listing sub-dir in /hd
    if path.starts_with("/hd/") {
        let names = super::fat::list_dir(&path[3..]);
        for name in names {
            cb(&name);
        }
        return;
    }

    // 3. Normal Memory VFS logic
    let fs = FS.lock();
    
    // Add "hd" to root listing
    if path == "/" {
        cb("hd");
    }

    let prefix = if path == "/" { String::new() } else { path.to_string() };
    let mut seen = Vec::new();

    for (entry, _) in fs.iter() {
        if entry == "/" { continue; }
        
        let name = if prefix.is_empty() {
            let rest = &entry[1..];
            if rest.contains('/') {
                let end = rest.find('/').unwrap();
                &rest[..end]
            } else {
                rest
            }
        } else {
            let prefix_slash = alloc::format!("{}/", prefix);
            if !entry.starts_with(&prefix_slash) { continue; }
            let rest = &entry[prefix_slash.len()..];
            if rest.contains('/') {
                let end = rest.find('/').unwrap();
                &rest[..end]
            } else {
                rest
            }
        };

        if name.is_empty() { continue; }
        let name_str = name.to_string();
        if !seen.contains(&name_str) {
            seen.push(name_str.clone());
            cb(&name_str);
        }
    }
}

/// List all children of a path and return them as a Vec of strings.
pub fn list_children_to_vec(path: &str) -> Vec<String> {
    let mut v = Vec::new();
    list_children(path, |name| {
        v.push(name.to_string());
    });
    v
}

