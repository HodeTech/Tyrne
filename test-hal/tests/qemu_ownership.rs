//! Run the actual BSP storage accessors against a simulated MPIDR.
mod cpu {
    use std::cell::Cell;
    thread_local!(pub(crate) static ID: Cell<u64> = const { Cell::new(0) });
    pub(crate) fn affinity() -> u64 {
        ID.get()
    }
    pub(crate) fn park() -> ! {
        panic!("park")
    }
}

#[path = "../../bsp-qemu-virt/src/primary.rs"]
mod primary;

use primary::{Owned, Primary};
use std::panic::catch_unwind;

#[test]
fn primary_rejects_wrong_affinity_and_duplicate_or_early_access() {
    static SLOT: Primary<u32> = Primary::new();
    assert!(catch_unwind(|| SLOT.get(&primary::require_primary())).is_err());
    for id in [1, 1 << 8, 1 << 16, 1 << 32] {
        cpu::ID.set(id);
        assert!(catch_unwind(|| SLOT.init(42)).is_err());
    }
    cpu::ID.set(0);
    SLOT.init(10);
    assert!(catch_unwind(|| SLOT.init(11)).is_err());
    cpu::ID.set(1);
    assert!(catch_unwind(|| SLOT.get(&primary::require_primary())).is_err());
    cpu::ID.set(0);
    assert_eq!(*SLOT.get(&primary::require_primary()), 10);
}

#[test]
fn exclusive_and_switch_borrows_reject_overlap() {
    static TABLE: Owned<u32> = Owned::new();
    TABLE.init(5);
    let here = primary::require_primary();
    {
        let mut exclusive = TABLE.borrow_mut(&here);
        assert!(catch_unwind(|| TABLE.borrow(&here)).is_err());
        assert!(catch_unwind(|| TABLE.borrow_mut(&here)).is_err());
        assert!(catch_unwind(|| {
            // SAFETY: A raw address is requested only, never dereferenced.
            // This exercises the switch boundary. Audit: UNSAFE-2026-0013.
            unsafe { TABLE.as_mut_ptr(&here) }
        })
        .is_err());
        *exclusive = 7;
    }
    // SAFETY: Unique primary after the guard dropped. Exercise the real
    // pointer handoff without a spanning borrow. Audit: UNSAFE-2026-0013.
    unsafe { *TABLE.as_mut_ptr(&here) = 8 };
    assert_eq!(*TABLE.borrow(&here), 8);
}
