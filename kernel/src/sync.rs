//! IRQ-masked transactions for shared kernel state (ADR-0050).
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};
use tyrne_hal::{Cpu, IrqGuard};

/// Busy owner, recursive attempt or exhausted exclusive-store retries.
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
    /// Returns [`Busy`] without invoking the operation on contention or
    /// exhaustion of the reservation retry budget, even without an owner.
    pub fn try_with<C: Cpu + ?Sized, R>(
        &self,
        cpu: &C,
        op: impl FnOnce(&mut T) -> R,
    ) -> Result<R, Busy> {
        IrqGuard::with(cpu, || {
            acquire(|| {
                self.held
                    .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            })?;
            // Reverse drop order also releases before IRQ restore on unwind.
            let _release = Release(&self.held);
            // SAFETY: The successful CAS excludes every other accessor until
            // Release drops. The callback result cannot borrow the cell. Safe
            // interior mutability alone cannot serialize CPUs. Audit: UNSAFE-2026-0035.
            Ok(op(unsafe { &mut *self.value.get() }))
        })
    }
}

// A strong CAS can retry lost reservations indefinitely on LL/SC targets.
// Stop immediately on an observed owner. Retry only spurious failures.
fn acquire(mut attempt: impl FnMut() -> Result<bool, bool>) -> Result<(), Busy> {
    for _ in 0..8 {
        match attempt() {
            Ok(_) => return Ok(()),
            Err(true) => return Err(Busy),
            Err(false) => {}
        }
    }
    Err(Busy)
}

#[cfg(test)]
impl<T> IrqLock<T> {
    // Successful-operation fixtures tolerate the same bounded Busy result
    // as production, including spurious failures under Miri. Never retry
    // an operation after the lock admitted it.
    pub(crate) fn test_transaction<C: Cpu + ?Sized, R>(
        &self,
        cpu: &C,
        mut op: impl FnMut(&mut T) -> R,
    ) -> Result<R, Busy> {
        for _ in 0..128 {
            if let Ok(value) = self.try_with(cpu, &mut op) {
                return Ok(value);
            }
            std::thread::yield_now();
        }
        Err(Busy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyrne_test_hal::FakeCpu;

    #[test]
    fn peer_observes_busy_with_its_own_mask_restored() {
        let lock = IrqLock::new(3u32);
        let cpu = FakeCpu::new();
        // Test-only synchronization with a peer performing one bounded
        // attempt, so it never waits for the owner to release.
        std::thread::scope(|scope| {
            assert_eq!(
                lock.test_transaction(&cpu, |_| {
                    scope
                        .spawn(|| {
                            let peer = FakeCpu::with_core_id(1);
                            assert_eq!(lock.try_with(&peer, |v| *v), Err(Busy));
                            assert!(peer.irqs_enabled());
                        })
                        .join()
                        .unwrap_or_else(|e| std::panic::resume_unwind(e));
                }),
                Ok(())
            );
        });
    }

    #[test]
    fn reservation_loss_is_bounded() {
        let mut calls = 0u8;
        assert_eq!(
            acquire(|| {
                calls = calls.saturating_add(1);
                Err(false)
            }),
            Err(Busy)
        );
        assert_eq!(calls, 8);
        assert_eq!(
            acquire(|| {
                calls = calls.saturating_add(1);
                Err(true)
            }),
            Err(Busy)
        );
        assert_eq!(calls, 9);
    }

    #[test]
    fn recursion_is_busy_and_masks_restore_exactly() {
        let cpu = FakeCpu::new();
        let lock = IrqLock::new(3u32);
        let dynamic: &dyn Cpu = &cpu;
        IrqGuard::with(dynamic, || {
            assert_eq!(
                lock.test_transaction(dynamic, |value| {
                    assert!(!cpu.irqs_enabled());
                    assert_eq!(lock.try_with(dynamic, |v| *v = 0), Err(Busy));
                    assert!(!cpu.irqs_enabled());
                    *value
                }),
                Ok(3)
            );
            assert!(!cpu.irqs_enabled());
        });
        assert!(!lock.held.load(Ordering::Acquire));
        assert_eq!(lock.test_transaction(dynamic, |v| *v), Ok(3));
        assert!(cpu.irqs_enabled());
    }
}
