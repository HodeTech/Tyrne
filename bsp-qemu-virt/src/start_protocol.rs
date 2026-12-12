//! One-shot QEMU virt startup, shared with the host firmware model.
//! The primary is the only requester. Slot 0 never receives `CPU_ON`.
use core::sync::atomic::{AtomicU32, Ordering};

pub(crate) const MAX: usize = 4;
pub(crate) const REQUESTED: u32 = 1;
pub(crate) const ENTERING: u32 = 2;
pub(crate) const READY: u32 = 3;
const STARTING: u32 = 0;
const COMPLETE: u32 = 1;
pub(crate) const ABORTED: u32 = 2;

pub(crate) const VERSION: u64 = 0x8400_0000;
pub(crate) const FEATURES: u64 = 0x8400_000a;
pub(crate) const CPU_ON: u64 = 0xc400_0003;
pub(crate) const AFFINITY_INFO: u64 = 0xc400_0004;

/// A moving counter gets the full elapsed-time budget. Consecutive
/// identical samples have a separate bound in case the counter stalls.
pub(crate) struct WaitBudget {
    start: u64,
    last: u64,
    ticks: u64,
    stall_limit: u32,
    stalled: u32,
}

impl WaitBudget {
    pub(crate) const fn new(start: u64, ticks: u64, stall_limit: u32) -> Self {
        Self {
            start,
            last: start,
            ticks,
            stall_limit,
            stalled: 0,
        }
    }

    pub(crate) fn within(&mut self, now: u64) -> bool {
        if now == self.last {
            self.stalled = self.stalled.saturating_add(1);
        } else {
            self.last = now;
            self.stalled = 0;
        }
        now.wrapping_sub(self.start) < self.ticks && self.stalled < self.stall_limit
    }
}

pub(crate) const STALL_POLLS: u32 = 1_000_000;

/// The assembly indexes one naturally aligned 32-bit word per CPU.
#[repr(C)]
pub(crate) struct Rendezvous {
    pub(crate) count: AtomicU32,
    pub(crate) rejected: AtomicU32,
    pub(crate) slots: [AtomicU32; MAX],
    pub(crate) phase: AtomicU32,
}

const _: () = {
    assert!(MAX == 4);
    assert!(core::mem::size_of::<AtomicU32>() == 4);
    assert!(core::mem::align_of::<AtomicU32>() == 4);
    assert!(core::mem::size_of::<Rendezvous>() == 28);
    assert!(core::mem::align_of::<Rendezvous>() == 4);
    assert!(core::mem::offset_of!(Rendezvous, count) == 0);
    assert!(core::mem::offset_of!(Rendezvous, rejected) == 4);
    assert!(core::mem::offset_of!(Rendezvous, phase) == 24);
    assert!(core::mem::offset_of!(Rendezvous, slots) == 8);
    assert!(REQUESTED == 1 && ENTERING == 2 && READY == 3);
    assert!(STARTING == 0 && COMPLETE == 1 && ABORTED == 2);
};

pub(crate) fn supported(count: u32, reset_el: u64, isolated: bool) -> bool {
    matches!((count, reset_el), (1, 1 | 2))
        || (!isolated && reset_el == 1 && (2..=4).contains(&count))
}

pub(crate) fn membership(count: u32, complete: bool) -> (u32, u32) {
    // The first mask describes the requested topology, including failed slots.
    let requested = if (1..=4).contains(&count) {
        (1 << count) - 1
    } else {
        0
    };
    (requested, if complete { requested } else { 0 })
}

/// Hardware access is private to the board. `CPU_ON` has no caller-supplied
/// entry or token. The host double can publish during the firmware call.
pub(crate) trait Platform {
    fn probe(&self, function: u64, arg: u64) -> u64;
    fn start(&self, id: u32) -> u64;
    fn now(&self) -> u64;
    fn target_if_valid(&self, id: u32) -> Option<u32>;
}

impl Rendezvous {
    pub(crate) const fn new() -> Self {
        Self {
            count: AtomicU32::new(0),
            phase: AtomicU32::new(STARTING),
            rejected: AtomicU32::new(0),
            slots: [const { AtomicU32::new(0) }; MAX],
        }
    }

    pub(crate) fn entering(&self, id: usize) -> bool {
        (1..MAX).contains(&id)
            && id < self.count.load(Ordering::Acquire) as usize
            && self.phase.load(Ordering::Acquire) == STARTING
            && self.slots[id].load(Ordering::Acquire) == ENTERING
    }

    pub(crate) fn admitted(&self) -> bool {
        self.phase.load(Ordering::Acquire) == COMPLETE
    }

    pub(crate) fn masks(&self) -> (u32, u32) {
        let count = self.count.load(Ordering::Acquire);
        membership(count, self.admitted())
    }

    /// CPU 0 permanently rejects a start that has not completed.
    pub(crate) fn abort(&self) {
        if self.phase.load(Ordering::Relaxed) == STARTING {
            self.phase.store(ABORTED, Ordering::Release);
        }
    }

    /// Only the primary may call this, once, after global initialization.
    /// CPU 0 alone writes count, requests and terminal phase. Lost peer
    /// claims can only set rejected. No unbounded exclusive retry here.
    pub(crate) fn admit(&self, hw: &impl Platform, count: u32, hz: u64, stall_limit: u32) -> bool {
        if self.phase.load(Ordering::Acquire) != STARTING {
            return false;
        }
        let valid = (1..=4).contains(&count)
            && self.count.load(Ordering::Relaxed) == 0
            && {
                self.count.store(count, Ordering::Release);
                self.prepare(hw, count, hz, stall_limit)
            }
            // Admission linearizes here. A later rejection cannot revoke it.
            && self.rejected.load(Ordering::Acquire) == 0;
        if valid {
            self.phase.store(COMPLETE, Ordering::Release);
        } else {
            self.abort();
        }
        valid
    }

    fn prepare(&self, hw: &impl Platform, count: u32, hz: u64, stall_limit: u32) -> bool {
        let Some(mut mask) = hw.target_if_valid(0) else {
            return false;
        };
        if count == 1 {
            return mask <= 1;
        }
        if hz == 0
            || stall_limit == 0
            || !mask.is_power_of_two()
            || mask >= 1 << count
            || hw.probe(VERSION, 0) >> 16 != 1
            || hw.probe(FEATURES, CPU_ON) != 0
            || hw.probe(FEATURES, AFFINITY_INFO) != 0
            || hw.probe(AFFINITY_INFO, 0) != 0
            || (1..count).any(|id| hw.probe(AFFINITY_INFO, u64::from(id)) != 1)
        {
            return false;
        }
        for id in 1..count {
            let slot = &self.slots[id as usize];
            if self.rejected.load(Ordering::Acquire) != 0 || slot.load(Ordering::Acquire) != 0 {
                return false;
            }
            // No peer can claim Empty. A concurrent rejection can overlap
            // this authorized request, but still wins before admission.
            slot.store(REQUESTED, Ordering::Release);
            let mut budget = WaitBudget::new(hw.now(), hz, stall_limit);
            if hw.start(id) != 0 {
                return false;
            }
            loop {
                let state = slot.load(Ordering::Acquire);
                if self.rejected.load(Ordering::Acquire) != 0 || !budget.within(hw.now()) {
                    return false;
                }
                if state == READY {
                    break;
                }
                if state != REQUESTED && state != ENTERING {
                    return false;
                }
                core::hint::spin_loop();
            }
            let Some(target) = hw.target_if_valid(id) else {
                return false;
            };
            if !target.is_power_of_two()
                || target >= 1 << count
                || mask & target != 0
                || hw.probe(AFFINITY_INFO, u64::from(id)) != 0
                || !budget.within(hw.now())
            {
                return false;
            }
            mask |= target;
        }
        mask == (1u32 << count) - 1
    }
}

/// The caller supplies the linked limits for the expected slot. The
/// record cannot choose its own bounds, identity or translation root.
pub(crate) struct Layout {
    pub(crate) pc: u64,
    pub(crate) stack: core::ops::Range<u64>,
    pub(crate) root: u64,
    pub(crate) tcr: u64,
    pub(crate) mair: u64,
    pub(crate) enable: u64,
}

impl Layout {
    pub(crate) fn target(&self, id: u32, report: [u64; 11]) -> Option<u32> {
        let [aff, target, pc, sp, el, mask, tcr, low, high, mair, ctl] = report;
        if aff != u64::from(id)
            || pc != self.pc
            || !self.stack.contains(&sp)
            || !sp.is_multiple_of(16)
            || el != 1
            || mask != 0x3c0
            || tcr != self.tcr
            || low != 0
            || high != self.root
            || mair != self.mair
            // QEMU virt EL1 policy. Pin M/C/I, A, SA/SA0, UMA,
            // nTWI/nTWE, WXN, E0E and EE without comparing reserved bits.
            || ctl & (self.enable | 0x030d_021a) != self.enable | 0x0005_0018
        {
            return None;
        }
        u32::try_from(target).ok()
    }
}

/// The qualified board uses the affinity as the GIC target bit index.
pub(crate) fn pinned_target(id: u32, target: u32) -> Option<u32> {
    (1u32.checked_shl(id) == Some(target)).then_some(target)
}
