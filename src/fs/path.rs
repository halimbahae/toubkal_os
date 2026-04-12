// fs/path.rs — Path resolution and state
use alloc::string::{String, ToString};

pub static mut CURRENT_DIR_STORAGE: [u8; 128] = [0u8; 128];
pub static mut CURRENT_DIR_LEN: usize = 0;

pub fn init() {
    unsafe {
        CURRENT_DIR_STORAGE[0] = b'/';
        CURRENT_DIR_LEN = 1;
    }
}

pub unsafe fn set_current_dir(path: &str) {
    let bytes = path.as_bytes();
    let len = bytes.len().min(127);
    
    CURRENT_DIR_STORAGE[..len].copy_from_slice(&bytes[..len]);
    CURRENT_DIR_LEN = len;
}

pub fn get_current_dir() -> &'static str {
    unsafe {
        core::str::from_utf8(&CURRENT_DIR_STORAGE[..CURRENT_DIR_LEN]).unwrap_or("/")
    }
}

pub fn resolve(current: &str, input: &str) -> String {
    let input = input.trim();
    if input.is_empty() || input == "." {
        return current.to_string();
    }
    if input.starts_with('/') {
        // Absolute path
        return normalize_path(input);
    }

    // Relative path
    let mut joined = String::new();
    joined.push_str(current);
    if !joined.ends_with('/') {
        joined.push('/');
    }
    joined.push_str(input);
    
    normalize_path(&joined)
}

fn normalize_path(path: &str) -> String {
    let mut parts: alloc::vec::Vec<&str> = alloc::vec::Vec::new();
    
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        } else if part == ".." {
            parts.pop();
        } else {
            parts.push(part);
        }
    }
    
    let mut normalized = String::new();
    normalized.push('/');
    normalized.push_str(&parts.join("/"));
    normalized
}
