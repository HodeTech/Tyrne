//! Interrupt controller dispatch and control.
//!
//! See [ADR-0011] for the original split and [ADR-0052] for completion tokens.
//!
//! [ADR-0052]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0052-pinned-preemption.md
//!
//! [ADR-0011]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0011-irq-controller-trait.md

/// A hardware interrupt line number.
///
/// Wide enough (`u32`) to cover every realistic interrupt controller —
/// `GICv3` addresses up to ~16 million lines. The newtype is there to keep
/// interrupt numbers type-distinct from other `u32` values in the kernel.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub struct IrqNumber(pub u32);

/// One active interrupt. Retain the entire acknowledgement and consume it
/// on the originating CPU and interface. No implicit MMIO on drop.
///
/// ```compile_fail
/// fn send<T: Send>() {}
/// send::<tyrne_hal::IrqAck<'static>>();
/// ```
#[must_use = "complete a real interrupt exactly once on this CPU"]
pub struct IrqAck<'a> {
    line: IrqNumber,
    value: u32,
    owner: *const (),
    issuer: core::any::TypeId,
    _borrow: core::marker::PhantomData<&'a ()>,
}

impl<'a> IrqAck<'a> {
    /// Wrap a real acknowledgement or the matching fake operation.
    ///
    /// # Safety
    ///
    /// Only the controller implementation may construct this value, once
    /// per real active interrupt, with the matching line and opaque value.
    /// The non-zero-sized owner must uniquely designate one pinned
    /// interface for the entire borrow. Raw identity is never logged.
    /// Callers must not invent a pending hardware operation. Audit: UNSAFE-2026-0040.
    // SAFETY: The pinned controller supplies one live acknowledgement per
    // active line. A safe public constructor could fabricate an interrupt
    // completion without device access. Audit: UNSAFE-2026-0040.
    pub unsafe fn from_controller<C: IrqController + 'static>(
        owner: &'a C,
        line: IrqNumber,
        value: u32,
    ) -> Self {
        // SAFETY: the device driver witnessed the actual acknowledgement.
        // A public safe constructor would allow forged device completion.
        // Carry the shared borrow until consumption. Audit: UNSAFE-2026-0040.
        const { assert!(core::mem::size_of::<C>() != 0) };
        Self {
            issuer: core::any::TypeId::of::<C>(),
            line,
            value,
            owner: core::ptr::from_ref(owner).cast(),
            _borrow: core::marker::PhantomData,
        }
    }

    /// Decoded line for dispatch, independent of source bits.
    #[must_use]
    pub const fn line(&self) -> IrqNumber {
        self.line
    }

    /// Consume at the matching controller. Reject cross-interface completion.
    #[must_use]
    pub fn complete<C: IrqController + 'static>(self, owner: &C) -> Option<u32> {
        (self.issuer == core::any::TypeId::of::<C>()
            && self.owner == core::ptr::from_ref(owner).cast())
        .then_some(self.value)
    }
}

/// Interrupt controller operations.
///
/// Covers the four primitives the kernel's ISR entry/exit path needs:
/// enable, disable, acknowledge the currently-pending interrupt, and
/// signal end-of-interrupt. Priority configuration, edge/level type
/// selection, per-CPU routing, SGI/IPI, nested interrupts, pending-clear,
/// active/pending queries, LPIs, and MSI are all out of v1 scope and
/// will arrive through their own ADRs.
///
/// # Contract
///
/// - **Object-safe.** The kernel uses `&dyn IrqController`.
/// - **`Send + Sync`.** Enforced at the bound.
/// - **No allocation.** Implementations must not touch the heap.
/// - **Idempotent enable/disable.** Calling `enable` on an already-enabled
///   line (or `disable` on an already-disabled line) is a no-op.
/// - **`acknowledge` returns `None` on spurious.** The GIC's spurious ID
///   (`GICv2` special IDs 1020–1023) and race-window empty reads are folded into `None`, so the
///   caller handles the "nothing to do" case explicitly.
/// - **`end_of_interrupt` takes the token from `acknowledge`.** The
///   caller must pair each successful `acknowledge` with one
///   `end_of_interrupt` using the returned token on the same CPU.
pub trait IrqController: Send + Sync {
    /// Enable delivery of the given interrupt line to the CPU.
    fn enable(&self, irq: IrqNumber);

    /// Suppress delivery of the given interrupt line.
    fn disable(&self, irq: IrqNumber);

    /// Acknowledge the currently-pending interrupt.
    ///
    /// Called at ISR entry. Reads the controller's acknowledge register,
    /// marks the top-pending interrupt as active and retains the full token.
    /// Returns `None` for a spurious interrupt (the `GIC` returns
    /// `INTID 1023` to signal this) or for a race where the interrupt
    /// disappeared before acknowledgement.
    fn acknowledge(&self) -> Option<IrqAck<'_>>;

    /// Signal end-of-interrupt for the given line.
    ///
    /// Called at ISR exit with the token returned by [`Self::acknowledge`].
    /// On `GICv3` this performs both Priority Drop and Deactivation; on
    /// `GICv2` it is a single EOI. The kernel does not distinguish.
    fn end_of_interrupt(&self, irq: IrqAck<'_>);
}
