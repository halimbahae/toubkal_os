// drivers/dmesg.rs — Kernel Diagnostic Message Buffer
//
// Uses a VecDeque as a proper O(1) ring buffer (previously used Vec::remove(0)
// which was O(n) on every eviction).  Timestamps are derived from the
// architecture's monotonic clock instead of a fake counter.

use alloc::collections::VecDeque;
use alloc::string::String;
use spin::{Mutex, Lazy};

// Size of the kernel ring buffer (number of log lines retained).
const KMSG_CAPACITY: usize = 512;

/// The kernel ring buffer — a fixed-capacity FIFO of formatted log strings.
pub static KMSG_BUFFER: Lazy<Mutex<VecDeque<String>>> =
    Lazy::new(|| Mutex::new(VecDeque::with_capacity(KMSG_CAPACITY)));

/// Push a log entry to the ring buffer.
///
/// Timestamps are sourced from [`crate::arch::monotonic_ms`], which reads the
/// hardware performance counter on each architecture.  On AArch64 this is
/// `CNTPCT_EL0 / CNTFRQ_EL0 * 1000`; on x86-64 it is RDTSC-based.
pub fn log(msg: &str) {
    let ms = crate::arch::monotonic_ms();
    let secs  = ms / 1000;
    let msecs = ms % 1000;

    let formatted = alloc::format!("[{:>5}.{:03}] {}", secs, msecs, msg);

    let mut buffer = KMSG_BUFFER.lock();
    if buffer.len() >= KMSG_CAPACITY {
        buffer.pop_front(); // O(1) eviction
    }
    buffer.push_back(formatted);
}
