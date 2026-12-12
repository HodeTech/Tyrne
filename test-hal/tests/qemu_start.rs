//! Executable firmware and publication controls for ADR-0050.
#[path = "../../bsp-qemu-virt/src/start_protocol.rs"]
mod protocol;

use protocol::{
    supported, Platform, Rendezvous, ABORTED, AFFINITY_INFO, CPU_ON, ENTERING, FEATURES, MAX,
    READY, REQUESTED, VERSION,
};
use std::cell::Cell;
use std::sync::atomic::Ordering;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Fault {
    None,
    Version,
    Feature(u64),
    Presence,
    Firmware(u64),
    Missing,
    CounterStall,
    Expired,
    ExpiredAfterRead,
    Duplicate,
    LateDuplicate,
    DuplicateTarget,
    WrongTarget,
    PermutedTargets,
    BadRecord,
    BadState,
    OffAfterReady,
}

struct Model {
    boot: Rendezvous,
    fault: Fault,
    calls: Cell<u32>,
    probes: Cell<u32>,
    ticks: Cell<u64>,
}

impl Model {
    fn new(fault: Fault) -> Self {
        Self {
            boot: Rendezvous::new(),
            fault,
            calls: Cell::new(0),
            probes: Cell::new(0),
            ticks: Cell::new(u64::MAX),
        }
    }
    fn run(&self, count: u32) -> bool {
        self.boot.admit(self, count, 10, protocol::STALL_POLLS)
    }
}

impl Platform for Model {
    fn probe(&self, function: u64, arg: u64) -> u64 {
        self.probes.set(self.probes.get() + 1);
        match function {
            VERSION if self.fault == Fault::Version => u64::MAX,
            VERSION => 0x10001,
            FEATURES if self.fault == Fault::Feature(arg) => u64::MAX,
            FEATURES => 0,
            AFFINITY_INFO if self.fault == Fault::Presence && arg == 2 => 0,
            AFFINITY_INFO if self.fault == Fault::OffAfterReady && arg != 0 => 1,
            AFFINITY_INFO => u64::from(arg > u64::from(self.calls.get())),
            _ => unreachable!(),
        }
    }

    fn start(&self, id: u32) -> u64 {
        assert!(id < self.boot.count.load(Ordering::Acquire));
        assert_eq!(id, self.calls.get() + 1);
        self.calls.set(id);
        let slot = &self.boot.slots[id as usize];
        assert_eq!(slot.swap(ENTERING, Ordering::AcqRel), REQUESTED);
        assert!(self.boot.entering(id as usize));
        assert_eq!(self.boot.masks().1, 0);
        match self.fault {
            Fault::Missing | Fault::CounterStall => return 0,
            Fault::BadState => {
                slot.store(7, Ordering::Release);
                return 0;
            }
            Fault::Expired => self.ticks.set(self.ticks.get().wrapping_add(10)),
            Fault::Duplicate => self.boot.rejected.store(1, Ordering::Release),
            _ => {}
        }
        // Firmware may return *after* the guest has already published.
        slot.store(READY, Ordering::Release);
        if let Fault::Firmware(code) = self.fault {
            code
        } else {
            0
        }
    }

    fn now(&self) -> u64 {
        let n = self.ticks.get();
        if self.fault != Fault::CounterStall {
            self.ticks.set(n.wrapping_add(1));
        }
        n
    }

    fn target_if_valid(&self, id: u32) -> Option<u32> {
        if id != 0 {
            assert_eq!(self.boot.slots[id as usize].load(Ordering::Acquire), READY);
            match self.fault {
                Fault::LateDuplicate => self.boot.rejected.store(1, Ordering::Release),
                Fault::ExpiredAfterRead => self.ticks.set(self.ticks.get().wrapping_add(10)),
                Fault::BadRecord => return None,
                Fault::DuplicateTarget => return Some(1),
                Fault::WrongTarget => return Some(1 << 6),
                _ => {}
            }
        }
        let target = if self.fault == Fault::PermutedTargets
            && id >= self.boot.count.load(Ordering::Relaxed) - 2
        {
            1 << (id ^ 1)
        } else {
            1 << id
        };
        protocol::pinned_target(id, target)
    }
}

#[test]
fn topology_is_checked_before_a_request() {
    assert!(supported(1, 2, true));
    assert!(supported(1, 1, true));
    for n in 2..=4 {
        assert!(supported(n, 1, false));
        assert!(!supported(n, 2, false));
        assert!(!supported(n, 1, true));
    }
    for n in [0, 5, 8, u32::MAX] {
        assert!(!supported(n, 1, false));
        assert!(!Model::new(Fault::None).run(n));
    }
    for fault in [
        Fault::Version,
        Fault::Feature(CPU_ON),
        Fault::Feature(AFFINITY_INFO),
        Fault::Presence,
    ] {
        let model = Model::new(fault);
        assert!(!model.run(4));
        assert_eq!(model.calls.get(), 0);
    }
}

#[test]
fn one_core_never_probes_and_early_ready_can_cross_counter_wrap() {
    for n in 1..=4 {
        let model = Model::new(Fault::None);
        assert!(model.run(n));
        assert_eq!(model.calls.get(), n - 1);
        if n == 1 {
            assert_eq!(model.probes.get(), 0);
        } else {
            assert!(model.probes.get() >= n);
        }
        assert!(!model.run(n));
        assert_eq!(model.calls.get(), n - 1);
        assert_eq!(model.boot.phase.load(Ordering::Acquire), 1);
    }
    assert_eq!(MAX, 4);
}

#[test]
fn early_ready_never_overrides_psci_failure_or_duplicate_claim() {
    for fault in [
        Fault::Firmware(u64::MAX),
        Fault::Firmware((-4i64).cast_unsigned()),
        Fault::Firmware((-5i64).cast_unsigned()),
        Fault::Firmware(99),
        Fault::Duplicate,
        Fault::OffAfterReady,
        Fault::BadState,
        Fault::BadRecord,
        Fault::WrongTarget,
        Fault::DuplicateTarget,
    ] {
        let model = Model::new(fault);
        assert!(!model.run(4));
        assert_eq!(model.calls.get(), 1);
        assert_eq!(model.boot.phase.load(Ordering::Acquire), ABORTED);
    }
    let model = Model::new(Fault::None);
    model.boot.slots[1].store(REQUESTED, Ordering::Release);
    assert!(!model.run(2));
    assert_eq!(model.calls.get(), 0);
}

#[test]
fn missing_or_expired_ready_is_terminal_even_if_the_counter_stalls() {
    for fault in [
        Fault::Missing,
        Fault::CounterStall,
        Fault::Expired,
        Fault::ExpiredAfterRead,
    ] {
        let model = Model::new(fault);
        assert!(!model.run(2));
        model.boot.slots[1].store(READY, Ordering::Release);
        assert!(!model.run(2));
        assert_eq!(model.boot.phase.load(Ordering::Acquire), ABORTED);
        assert_eq!(model.calls.get(), 1);
    }
    assert!(!Model::new(Fault::None)
        .boot
        .admit(&Model::new(Fault::None), 2, 0, 1));
}

#[test]
fn reject_wrong_stack_affinity_or_live_registers() {
    let layout = protocol::Layout {
        pc: 0x1000,
        stack: 0x4000..0x8000,
        root: 0x3000,
        tcr: 0x2_b510_3590,
        mair: 0xff00,
        enable: 0x1005,
    };
    let report = [
        1,
        2,
        0x1000,
        0x7ff0,
        1,
        0x3c0,
        layout.tcr,
        0,
        layout.root,
        layout.mair,
        layout.enable | 0x0005_0018,
    ];
    assert_eq!(layout.target(1, report), Some(2));
    for bit in [1, 3, 4, 9, 16, 18, 19, 24, 25] {
        let mut invalid = report;
        invalid[10] ^= 1 << bit;
        assert_eq!(layout.target(1, invalid), None);
    }
    for (slot, value) in [
        (0, 1 << 32 | 1),
        (0, 0x101),
        (1, 1 << 33),
        (2, 0x2000),
        (2, 0x1001),
        (2, 0x1004),
        (3, 0x8000),
        (3, 0x8001),
        (3, 0xbff0),
        (3, 0x7ff8),
        (4, 2),
        (5, 0),
        (6, 0),
        (7, 4096),
        (8, 0),
        (9, 0),
        (10, 0),
        (10, layout.enable | 0x200),
    ] {
        let mut invalid = report;
        invalid[slot] = value;
        assert_eq!(layout.target(1, invalid), None);
    }
}

#[test]
fn permuted_targets_abort_before_publishing_membership() {
    for count in [2, 4] {
        let model = Model::new(Fault::PermutedTargets);
        assert!(!model.run(count));
        assert_eq!(model.boot.masks(), ((1 << count) - 1, 0));
        assert_eq!(model.boot.phase.load(Ordering::Acquire), ABORTED);
        assert_eq!(model.calls.get(), count - 2);
    }
}

#[test]
fn moving_counter_keeps_full_budget_even_when_some_samples_repeat() {
    let mut budget = protocol::WaitBudget::new(u64::MAX - 2, 10, 3);
    for offset in 0..10 {
        let tick = (u64::MAX - 2).wrapping_add(offset);
        assert!(budget.within(tick));
        assert!(budget.within(tick));
    }
    assert!(!budget.within(7));
    let mut stalled = protocol::WaitBudget::new(4, 10, 2);
    assert!(stalled.within(4));
    assert!(!stalled.within(4));
}

#[test]
fn last_acquire_decides_admission_even_after_a_valid_ready() {
    for n in [2, 4] {
        let failed = Model::new(Fault::LateDuplicate);
        assert!(!failed.run(n));
        assert_eq!(failed.calls.get(), 1);
        assert_eq!(failed.boot.slots[1].load(Ordering::Acquire), READY);
        assert_eq!(failed.boot.phase.load(Ordering::Acquire), ABORTED);
        assert!(!failed.run(n));

        let completed = Model::new(Fault::None);
        assert!(completed.run(n));
        completed.boot.rejected.store(1, Ordering::Release);
        assert!(!completed.run(n));
        assert_eq!(completed.boot.phase.load(Ordering::Acquire), 1);
        assert_eq!(completed.boot.slots[1].load(Ordering::Acquire), READY);
    }
}

#[test]
fn masks_distinguish_requested_topology_from_completed_admission() {
    assert_eq!(protocol::membership(1, true), (1, 1));
    assert_eq!(protocol::membership(1, false), (1, 0));
    assert_eq!(protocol::membership(5, true), (0, 0));
    let model = Model::new(Fault::None);
    assert_eq!(model.boot.masks(), (0, 0));
    for bad in [0, 1, 4, usize::MAX] {
        assert!(!model.boot.entering(bad));
    }
    assert!(model.run(4));
    assert_eq!(model.boot.masks(), (15, 15));
    assert!(!model.boot.entering(1));
    let failed = Model::new(Fault::Missing);
    assert!(!failed.run(3));
    assert_eq!(failed.boot.masks(), (7, 0));
    assert!(!failed.boot.entering(1));
}

#[test]
fn invalid_budget_precedes_secondary_power_on() {
    for (hz, limit) in [(0, 1), (1, 0)] {
        let model = Model::new(Fault::None);
        assert!(!model.boot.admit(&model, 2, hz, limit));
        assert_eq!(model.calls.get(), 0);
        assert_eq!(model.boot.masks(), (3, 0));
    }
}
