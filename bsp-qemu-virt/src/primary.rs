//! Affinity-zero and pinned local storage. Initialize each bank in masked boot.
//! After dispatch the IRQ reads only immutable CPU and GIC handles.
use crate::cpu::{affinity, park};
use core::cell::{OnceCell, Ref, RefCell, RefMut};

/// Proof of primary identity in one pinned execution context. This is
/// neither a lock nor a transferable permit. Recheck at each trap entry.
/// A migration policy must replace this assumption before moving a task.
pub(crate) struct Access(Local);

impl core::ops::Deref for Access {
    type Target = Local;
    fn deref(&self) -> &Local {
        &self.0
    }
}

pub(crate) struct Local {
    index: usize,
    _pinned: core::marker::PhantomData<*mut ()>,
}

#[cfg(target_os = "none")]
impl Local {
    /// Run code needs a completed C1 bank and the setup release.
    #[cfg(any(feature = "irq-check", feature = "preempt"))]
    pub(crate) fn admitted() -> Self {
        let id = usize::try_from(affinity()).unwrap_or_else(|_| crate::run::fail());
        if id >= 4 || !crate::run::started() || crate::startup::online() & (1 << id) == 0 {
            crate::run::fail();
        }
        Self {
            index: id,
            _pinned: core::marker::PhantomData,
        }
    }

    #[cfg(any(feature = "irq-check", feature = "preempt"))]
    pub(crate) const fn id(&self) -> usize {
        self.index
    }
}

impl Local {
    /// Before admission only the winning stub can initialize a peer bank.
    pub(crate) fn entering() -> Self {
        let id = usize::try_from(affinity()).unwrap_or_else(|_| park());
        if !(1..4).contains(&id) || !crate::startup::entering(id) {
            park();
        }
        Self {
            index: id,
            _pinned: core::marker::PhantomData,
        }
    }
}

/// No accessor accepts a caller-selected index. No access after migration.
pub(crate) struct PerCore<T>([OnceCell<T>; 4]);

// SAFETY: A CPU constructs and accesses only its own element, once per
// physical affinity. C2 pins all contexts. Initialization runs masked,
// peers cannot escape Entering and the only IRQ reader uses the separate
// immutable CPU and GIC cells. OnceCell cannot establish CPU identity on its own.
// Audit: UNSAFE-2026-0038.
unsafe impl<T> Sync for PerCore<T> {}

impl<T: 'static> PerCore<T> {
    pub(crate) const fn new() -> Self {
        Self([const { OnceCell::new() }; 4])
    }

    pub(crate) fn init(&'static self, here: &Local, value: T) {
        if self.0[here.index].set(value).is_err() {
            park();
        }
    }

    pub(crate) fn get<'a>(&'static self, here: &'a Local) -> &'a T {
        self.0[here.index].get().unwrap_or_else(|| park())
    }
}

impl<T: 'static> PerCore<RefCell<T>> {
    pub(crate) fn borrow<'a>(&'static self, here: &'a Local) -> Ref<'a, T> {
        self.get(here).borrow()
    }

    /// # Safety
    ///
    /// The primary switch bridge must end borrows before any switch and
    /// keep this pinned slot initialized for all future resumptions. No
    /// raw access during a conflicting borrow. Audit: UNSAFE-2026-0013.
    // SAFETY: The primary switch bridge owns the initialized local slot. A
    // borrow guard cannot survive suspension, so later raw accesses require
    // renewed exclusion. Audit: UNSAFE-2026-0013.
    pub(crate) unsafe fn as_mut_ptr(&'static self, here: &Access) -> *mut T {
        // SAFETY: the pinned primary slot outlives every caller. Verify
        // dynamic exclusion now and release the temporary RefMut before
        // handoff. A retained guard would conflict on resumption. Later
        // access remains the bridge's obligation. Audit: UNSAFE-2026-0013.
        let slot = self.get(here);
        if slot.try_borrow_mut().is_err() {
            park();
        }
        slot.as_ptr()
    }
}

#[inline]
pub(crate) fn require_primary() -> Access {
    if affinity() != 0 {
        park();
    }
    Access(Local {
        index: 0,
        _pinned: core::marker::PhantomData,
    })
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

    /// A recorded address is an identity only. Obtain the reference from
    /// the live cell with a checked borrow, never from the recorded pointer.
    pub(crate) fn claim<'a>(
        &'static self,
        here: &'a Access,
        recorded: *mut T,
    ) -> Option<RefMut<'a, T>> {
        let cell = self.0.get(here);
        if cell.as_ptr() != recorded {
            return None;
        }
        cell.try_borrow_mut().ok()
    }

    /// # Safety
    ///
    /// Only the primary's switch bridge or registered task table may use
    /// this pointer. End all conflicting borrows before dereferencing and
    /// end each exclusive reference before switching. Never move the value.
    /// A borrow guard cannot span the raw handoff. Audit: UNSAFE-2026-0013.
    // SAFETY: The primary owns this pinned cell and excludes conflicting
    // accesses on each use. A retained reference would span a switch or
    // conflict with a later table borrow. Audit: UNSAFE-2026-0013.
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
