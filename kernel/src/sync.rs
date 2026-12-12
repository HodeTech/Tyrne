//! IRQ-masked transactions for shared kernel state (ADR-0050).
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};
use tyrne_hal::{Cpu, IrqGuard};

/// The owner is busy. This includes recursion on the same core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Busy;

/// Bounded, non-reentrant exclusion. A successful transaction owns the
/// entire operation, including any rollback. The callback must never
/// switch, park, log, wait for another lock or re-enable interrupts.
pub struct IrqLock<T> {
    held: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: Only the successful acquire may access the cell. Release on
// scope exit hands off the writes. T can cross cores only when Send.
// An IRQ mask alone cannot exclude a peer, and core has no safe mutex.
// Audit: UNSAFE-2026-0035.
unsafe impl<T: Send> Sync for IrqLock<T> {}

struct Release<'a>(&'a AtomicBool);

impl Drop for Release<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl<T> IrqLock<T> {
    /// Create an unlocked object.
    pub const fn new(value: T) -> Self {
        Self {
            held: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    /// Execute one operation without exporting a reference or a lock guard.
    ///
    /// # Errors
    ///
    /// Returns [`Busy`] without invoking the operation on contention.
    pub fn try_with<C: Cpu + ?Sized, R>(
        &self,
        cpu: &C,
        op: impl FnOnce(&mut T) -> R,
    ) -> Result<R, Busy> {
        let _irq = IrqGuard::new(cpu);
        self.held
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| Busy)?;
        // Reverse drop order also releases before IRQ restore on unwind.
        let _release = Release(&self.held);
        // SAFETY: The successful CAS excludes every other accessor until
        // Release drops. The callback result cannot borrow the cell. Safe
        // interior mutability alone cannot serialize CPUs. Audit: UNSAFE-2026-0035.
        Ok(op(unsafe { &mut *self.value.get() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyrne_test_hal::FakeCpu;

    #[test]
    fn recursion_is_busy_and_masks_restore_exactly() {
        let cpu = FakeCpu::new();
        let lock = IrqLock::new(3u32);
        let dynamic: &dyn Cpu = &cpu;
        {
            let _outer = IrqGuard::new(dynamic);
            assert_eq!(
                lock.try_with(dynamic, |value| {
                    assert!(!cpu.irqs_enabled());
                    assert_eq!(lock.try_with(dynamic, |v| *v = 0), Err(Busy));
                    assert!(!cpu.irqs_enabled());
                    *value
                }),
                Ok(3)
            );
            assert!(!cpu.irqs_enabled());
        }
        assert_eq!(lock.try_with(dynamic, |v| *v), Ok(3));
        assert!(cpu.irqs_enabled());
    }
}
