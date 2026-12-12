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

mod startup {
    pub(crate) fn entering(id: usize) -> bool {
        (1..4).contains(&id) && super::cpu::affinity() == id as u64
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

#[test]
fn pinned_banks_are_distinct_and_reject_reentry() {
    use primary::{Local, PerCore};
    use std::cell::RefCell;
    static BANK: PerCore<RefCell<u64>> = PerCore::new();
    for bad in [0, 4, 1 << 8, 1 << 32, u64::MAX] {
        cpu::ID.set(bad);
        assert!(catch_unwind(Local::entering).is_err());
    }
    cpu::ID.set(0);
    let here = primary::require_primary();
    BANK.init(&here, RefCell::new(99));
    std::thread::scope(|scope| {
        for id in 1..4 {
            scope.spawn(move || {
                cpu::ID.set(id);
                let local = Local::entering();
                BANK.init(&local, RefCell::new(id));
                assert!(catch_unwind(|| BANK.init(&local, RefCell::new(6))).is_err());
                assert_eq!(*BANK.borrow(&local), id);
            });
        }
    });
    let shared = BANK.borrow(&here);
    assert_eq!(*shared, 99);
    // SAFETY: Request the address only, without dereferencing. The
    // conflicting borrow must reject handoff. Audit: UNSAFE-2026-0013.
    assert!(catch_unwind(|| unsafe { BANK.as_mut_ptr(&here) }).is_err());
}

#[test]
fn table_identity_never_materializes_an_alias() {
    static TABLE: Owned<u32> = Owned::new();
    let here = primary::require_primary();
    TABLE.init(13);
    // SAFETY: The address is opaque and the registered slot is stable.
    // This tests the raw identity handoff. Audit: UNSAFE-2026-0013.
    let registered = unsafe { TABLE.as_mut_ptr(&here) };
    assert!(TABLE.claim(&here, std::ptr::null_mut()).is_none());
    let mut unrelated = 13;
    assert!(TABLE.claim(&here, &raw mut unrelated).is_none());
    let shared = TABLE.borrow(&here);
    assert!(TABLE.claim(&here, registered).is_none());
    assert_eq!(*shared, 13);
    drop(shared);
    let mut writer = TABLE.claim(&here, registered).unwrap();
    assert!(TABLE.claim(&here, registered).is_none());
    *writer = 7;
    drop(writer);
    assert_eq!(*TABLE.borrow(&here), 7);
}
