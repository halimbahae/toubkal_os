// src/process/lock.rs — IRQ-safe spinlock wrapper

use spin::{Mutex, MutexGuard};

pub struct IrqSafeMutex<T> {
    inner: Mutex<T>,
}

impl<T> IrqSafeMutex<T> {
    pub const fn new(data: T) -> Self {
        Self {
            inner: Mutex::new(data),
        }
    }

    pub fn lock(&self) -> IrqSafeMutexGuard<'_, T> {
        // Disable interrupts before acquiring the spinlock to prevent deadlocks
        let saved_state = crate::arch::disable_irq();
        IrqSafeMutexGuard {
            guard: self.inner.lock(),
            saved_state,
        }
    }
}

pub struct IrqSafeMutexGuard<'a, T> {
    guard: MutexGuard<'a, T>,
    saved_state: usize,
}

impl<'a, T> core::ops::Deref for IrqSafeMutexGuard<'a, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<'a, T> core::ops::DerefMut for IrqSafeMutexGuard<'a, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

impl<'a, T> Drop for IrqSafeMutexGuard<'a, T> {
    fn drop(&mut self) {
        // The inner guard drops first implicitly, then we restore the interrupt state
        crate::arch::restore_irq(self.saved_state);
    }
}
