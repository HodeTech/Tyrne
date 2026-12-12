//! Deterministic fake [`tyrne_hal::IrqController`] for host-side tests.

use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;
use tyrne_hal::{IrqAck, IrqController, IrqNumber};

/// Architectural maximum INTID; mirrors `QemuVirtGic`'s `GIC_MAX_IRQ`
/// (= 1020). Any `enable` / `disable` call with `irq.0 >= FAKE_MAX_IRQ`
/// panics, matching the real BSP, so kernel logic that miscomputes an
/// out-of-range IRQ number fails on the host just as it would on hardware
/// (where the register offset would escape the distributor MMIO window).
const FAKE_MAX_IRQ: u32 = 1020;

/// A [`IrqController`] whose enable set, pending queue, and EOI history
/// are visible to tests.
///
/// Tests populate the pending queue with [`Self::inject`] and then call
/// code under test that uses [`IrqController::acknowledge`] /
/// [`IrqController::end_of_interrupt`]. The fake records each call so
/// tests can assert on the sequence.
pub struct FakeIrqController {
    state: Mutex<FakeIrqState>,
}

struct FakeIrqState {
    enabled: HashSet<IrqNumber>,
    pending: VecDeque<(IrqNumber, u32)>,
    tokens: Vec<u32>,
    eoi_history: Vec<IrqNumber>,
}

impl FakeIrqController {
    /// Construct a new `FakeIrqController` with no lines enabled and an
    /// empty pending queue.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(FakeIrqState {
                enabled: HashSet::new(),
                pending: VecDeque::new(),
                tokens: Vec::new(),
                eoi_history: Vec::new(),
            }),
        }
    }

    /// Inject a pending interrupt. Special IDs 1020 through 1023
    /// model an empty GIC acknowledgement.
    ///
    /// The fake does not check that `irq` is enabled — tests that want
    /// to verify enable-gating can compose `is_enabled` with this.
    ///
    /// # Panics
    ///
    /// Panics on IDs above 1023 or a poisoned mutex.
    pub fn inject(&self, irq: IrqNumber) {
        assert!(irq.0 <= 1023, "invalid GICv2 interrupt ID");
        self.locked().pending.push_back((irq, irq.0));
    }

    /// Return whether the given line is currently enabled.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex has been poisoned.
    #[must_use]
    pub fn is_enabled(&self, irq: IrqNumber) -> bool {
        self.locked().enabled.contains(&irq)
    }

    /// Return the number of pending interrupts that have not yet been
    /// acknowledged.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex has been poisoned.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.locked().pending.len()
    }

    /// Return a snapshot of every interrupt that has been
    /// end-of-interrupted, in the order `end_of_interrupt` was called.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex has been poisoned.
    #[must_use]
    pub fn eoi_history(&self) -> Vec<IrqNumber> {
        self.locked().eoi_history.clone()
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, FakeIrqState> {
        self.state.lock().expect("FakeIrqController mutex poisoned")
    }
}

impl Default for FakeIrqController {
    fn default() -> Self {
        Self::new()
    }
}

impl IrqController for FakeIrqController {
    fn enable(&self, irq: IrqNumber) {
        // Mirror QemuVirtGic::enable's architectural range guard so a
        // kernel bug that constructs an out-of-range IrqNumber fails on
        // the host instead of giving false confidence (C8-004 / X4c-009).
        assert!(
            irq.0 < FAKE_MAX_IRQ,
            "FakeIrqController::enable: irq.0 = {} exceeds architectural max {}",
            irq.0,
            FAKE_MAX_IRQ,
        );
        self.locked().enabled.insert(irq);
    }

    fn disable(&self, irq: IrqNumber) {
        assert!(
            irq.0 < FAKE_MAX_IRQ,
            "FakeIrqController::disable: irq.0 = {} exceeds architectural max {}",
            irq.0,
            FAKE_MAX_IRQ,
        );
        self.locked().enabled.remove(&irq);
    }

    fn acknowledge(&self) -> Option<IrqAck<'_>> {
        let (line, value) = self.locked().pending.pop_front()?;
        if line.0 >= FAKE_MAX_IRQ {
            return None;
        }
        // SAFETY: consuming one injected pending operation is the fake
        // equivalent of reading IAR. It cannot target a different controller.
        // The HAL prevents safe token fabrication. Audit: UNSAFE-2026-0040.
        Some(unsafe { IrqAck::from_controller(self, line, value) })
    }

    fn end_of_interrupt(&self, irq: IrqAck<'_>) {
        let line = irq.line();
        let value = irq.complete(self).expect("wrong interrupt controller");
        let mut state = self.locked();
        state.eoi_history.push(line);
        state.tokens.push(value);
    }
}

#[cfg(test)]
mod tests {
    use super::FakeIrqController;
    use tyrne_hal::{IrqController, IrqNumber};

    #[test]
    fn matching_address_alone_cannot_authorize_a_wrapper() {
        #[repr(transparent)]
        struct Wrapper(FakeIrqController);
        impl IrqController for Wrapper {
            fn enable(&self, irq: IrqNumber) {
                self.0.enable(irq);
            }
            fn disable(&self, irq: IrqNumber) {
                self.0.disable(irq);
            }
            fn acknowledge(&self) -> Option<tyrne_hal::IrqAck<'_>> {
                self.0.acknowledge()
            }
            fn end_of_interrupt(&self, ack: tyrne_hal::IrqAck<'_>) {
                self.0.end_of_interrupt(ack);
            }
        }
        let wrapped = Wrapper(FakeIrqController::new());
        wrapped.0.inject(IrqNumber(27));
        assert!(wrapped.acknowledge().unwrap().complete(&wrapped).is_none());
    }

    #[test]
    fn special_acknowledgements_never_create_completion_tokens() {
        let ic = FakeIrqController::new();
        for id in 1020..=1023 {
            ic.inject(IrqNumber(id));
            assert!(ic.acknowledge().is_none());
        }
        assert_eq!(ic.pending_count(), 0);
        assert!(ic.eoi_history().is_empty());
    }

    #[test]
    fn enable_marks_line_as_enabled() {
        let ic = FakeIrqController::new();
        assert!(!ic.is_enabled(IrqNumber(30)));
        ic.enable(IrqNumber(30));
        assert!(ic.is_enabled(IrqNumber(30)));
    }

    #[test]
    fn enable_is_idempotent() {
        let ic = FakeIrqController::new();
        ic.enable(IrqNumber(30));
        ic.enable(IrqNumber(30));
        assert!(ic.is_enabled(IrqNumber(30)));
    }

    #[test]
    fn disable_removes_enabled_state() {
        let ic = FakeIrqController::new();
        ic.enable(IrqNumber(30));
        ic.disable(IrqNumber(30));
        assert!(!ic.is_enabled(IrqNumber(30)));
    }

    #[test]
    fn acknowledge_returns_none_when_queue_empty() {
        let ic = FakeIrqController::new();
        assert!(ic.acknowledge().is_none());
    }

    #[test]
    fn acknowledge_returns_pending_fifo() {
        let ic = FakeIrqController::new();
        ic.inject(IrqNumber(30));
        ic.inject(IrqNumber(31));
        let token = ic.acknowledge().unwrap();
        assert_eq!(token.line(), IrqNumber(30));
        ic.end_of_interrupt(token);
        let token = ic.acknowledge().unwrap();
        assert_eq!(token.line(), IrqNumber(31));
        ic.end_of_interrupt(token);
        assert!(ic.acknowledge().is_none());
    }

    #[test]
    fn completion_keeps_source_bits_and_rejects_another_interface() {
        let ic = FakeIrqController::new();
        let other = FakeIrqController::new();
        for value in [0x402, 0x802] {
            ic.locked().pending.push_back((IrqNumber(2), value));
            let ack = ic.acknowledge().unwrap();
            assert_eq!(ack.line(), IrqNumber(2));
            ic.end_of_interrupt(ack);
        }
        assert_eq!(ic.locked().tokens, [0x402, 0x802]);
        ic.inject(IrqNumber(27));
        assert!(ic.acknowledge().unwrap().complete(&other).is_none());
        assert!(other.eoi_history().is_empty());
    }

    #[test]
    fn end_of_interrupt_records_irq_in_order() {
        let ic = FakeIrqController::new();
        ic.inject(IrqNumber(30));
        ic.end_of_interrupt(ic.acknowledge().unwrap());
        ic.inject(IrqNumber(31));
        ic.end_of_interrupt(ic.acknowledge().unwrap());
        assert_eq!(ic.eoi_history(), vec![IrqNumber(30), IrqNumber(31)]);
    }

    #[test]
    fn ack_eoi_cycle_leaves_clean_state() {
        let ic = FakeIrqController::new();
        ic.enable(IrqNumber(30));
        ic.inject(IrqNumber(30));
        assert_eq!(ic.pending_count(), 1);

        let irq = ic.acknowledge().expect("pending IRQ must ack");
        assert_eq!(irq.line(), IrqNumber(30));
        assert_eq!(ic.pending_count(), 0);

        ic.end_of_interrupt(irq);
        assert_eq!(ic.eoi_history(), vec![IrqNumber(30)]);
    }

    #[test]
    #[should_panic(expected = "exceeds architectural max")]
    fn enable_panics_on_out_of_range_irq() {
        let ic = FakeIrqController::new();
        // 1020 is the first out-of-range INTID (== FAKE_MAX_IRQ); the
        // spurious sentinel 1023 is also above the bound.
        ic.enable(IrqNumber(1020));
    }

    #[test]
    #[should_panic(expected = "exceeds architectural max")]
    fn disable_panics_on_out_of_range_irq() {
        let ic = FakeIrqController::new();
        ic.disable(IrqNumber(1023));
    }

    #[test]
    fn disabled_irq_can_still_be_injected_for_test_purposes() {
        // The fake does not enforce enable-gating on inject; it's up to
        // tests to compose is_enabled with inject behaviour. Documents
        // the intended use.
        let ic = FakeIrqController::new();
        assert!(!ic.is_enabled(IrqNumber(30)));
        ic.inject(IrqNumber(30));
        let token = ic.acknowledge().unwrap();
        assert_eq!(token.line(), IrqNumber(30));
        ic.end_of_interrupt(token);
    }
}
