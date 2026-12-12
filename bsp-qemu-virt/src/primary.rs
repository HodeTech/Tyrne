//! Affinity-zero storage. The BSP initializes all slots in masked boot.
//! After dispatch only the immutable GIC handle is read from IRQ context.
use crate::cpu::{affinity, park};
use core::cell::{OnceCell, Ref, RefCell, RefMut};

/// Proof of primary identity in one pinned execution context. This is
/// neither a lock nor a transferable permit. Recheck at each trap entry.
/// A migration policy must replace this assumption before moving a task.
pub(crate) struct Access(core::marker::PhantomData<*mut ()>);

#[inline]
pub(crate) fn require_primary() -> Access {
    if affinity() != 0 {
        park();
    }
    Access(core::marker::PhantomData)
}

/// Only static storage is accessible. No cell reference escapes this module.
pub(crate) struct Primary<T>(OnceCell<T>);

// SAFETY: Only the primary can reach the cell. All accesses are static,
// initialization is one-shot before IRQ admission, and the IRQ never
// touches mutable slots. A bare OnceCell cannot enforce CPU ownership.
// Audit: UNSAFE-2026-0010.
unsafe impl<T> Sync for Primary<T> {}

impl<T: 'static> Primary<T> {
    pub(crate) const fn new() -> Self {
        Self(OnceCell::new())
    }

    pub(crate) fn init(&'static self, value: T) {
        require_primary();
        assert!(self.0.set(value).is_ok(), "duplicate boot publication");
    }

    #[allow(
        clippy::expect_used,
        reason = "missing primary boot publication is a fatal invariant"
    )]
    pub(crate) fn get(&'static self, _here: &Access) -> &'static T {
        self.0
            .get()
            .expect("primary slot accessed before initialization")
    }
}

/// Dynamic borrow checks cover accesses outside the ADR-0021 switch bridge.
pub(crate) struct Owned<T>(Primary<RefCell<T>>);

impl<T: 'static> Owned<T> {
    pub(crate) const fn new() -> Self {
        Self(Primary::new())
    }

    pub(crate) fn init(&'static self, value: T) {
        self.0.init(RefCell::new(value));
    }

    pub(crate) fn borrow(&'static self, here: &Access) -> Ref<'static, T> {
        self.0.get(here).borrow()
    }

    pub(crate) fn borrow_mut(&'static self, here: &Access) -> RefMut<'static, T> {
        self.0.get(here).borrow_mut()
    }

    /// # Safety
    ///
    /// Only the primary's switch bridge or registered task table may use
    /// this pointer. End all conflicting borrows before dereferencing and
    /// end each exclusive reference before switching. Never move the value.
    /// A borrow guard cannot span the raw handoff. Audit: UNSAFE-2026-0013.
    pub(crate) unsafe fn as_mut_ptr(&'static self, here: &Access) -> *mut T {
        // SAFETY: A checked RefMut cannot span the ADR-0021 handoff.
        // The slot is initialized and unborrowed here. Only the caller can
        // ensure uniqueness at each later dereference. Audit: UNSAFE-2026-0013.
        let cell = self.0.get(here);
        assert!(
            cell.try_borrow_mut().is_ok(),
            "conflicting primary switch borrow"
        );
        cell.as_ptr()
    }
}
