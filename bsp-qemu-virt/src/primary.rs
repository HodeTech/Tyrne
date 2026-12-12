//! Affinity-zero storage. The BSP initializes all slots in masked boot.
//! After dispatch only the immutable GIC handle is read from IRQ context.
use crate::cpu::{affinity, park};
use core::cell::{OnceCell, Ref, RefCell, RefMut};

#[inline]
pub(crate) fn require_primary() {
    if affinity() != 0 {
        park();
    }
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

    pub(crate) fn get(&'static self) -> &'static T {
        require_primary();
        self.0.get().unwrap_or_else(|| park())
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

    pub(crate) fn borrow(&'static self) -> Ref<'static, T> {
        self.0.get().borrow()
    }

    pub(crate) fn borrow_mut(&'static self) -> RefMut<'static, T> {
        self.0.get().borrow_mut()
    }

    /// # Safety
    ///
    /// Only the primary's switch bridge or registered task table may use
    /// this pointer. End all conflicting borrows before dereferencing and
    /// end each exclusive reference before switching. Never move the value.
    /// A borrow guard cannot span the raw handoff. Audit: UNSAFE-2026-0013.
    pub(crate) unsafe fn as_mut_ptr(&'static self) -> *mut T {
        let cell = self.0.get();
        if cell.try_borrow_mut().is_err() {
            park();
        }
        cell.as_ptr()
    }
}
