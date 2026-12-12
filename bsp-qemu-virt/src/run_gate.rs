//! ADR-0052. One writer per report. CPU 0 alone commits the phase.
use core::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Release},
};

const EXECUTE: u32 = 1;
const ABORTED: u32 = 2;

/// Only a local deadline expiry is a new diagnostic. A peer observing
/// an existing abort acknowledges stop without claiming the fault.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Decision {
    Execute,
    Observed,
    Expired,
}

pub(crate) struct Gate {
    ready: [AtomicU32; 4],
    decision: AtomicU32,
}

impl Gate {
    pub(crate) const fn new() -> Self {
        Self {
            ready: [const { AtomicU32::new(0) }; 4],
            decision: AtomicU32::new(0),
        }
    }

    pub(crate) fn publish(&self, id: usize) {
        self.ready[id].store(1, Release);
    }

    /// Only the coordinator calls this, once. The final failure load
    /// separates failed setup from a late fault invalidating a live run.
    pub(crate) fn decide(
        &self,
        count: usize,
        failure: &AtomicU32,
        mut within: impl FnMut() -> bool,
        before_publish: impl FnOnce(),
    ) -> Decision {
        let mut complete = false;
        while within() && (1..=4).contains(&count) && failure.load(Acquire) == 0 {
            if self.ready[..count].iter().all(|r| r.load(Acquire) == 1) {
                // A peer can publish during a descheduled observation.
                // Check the counter again after the last acquire.
                complete = within();
                break;
            }
            core::hint::spin_loop();
        }
        let result = if failure.load(Acquire) != 0 {
            Decision::Observed
        } else if complete {
            Decision::Execute
        } else {
            expire(failure)
        };
        let phase = if result == Decision::Execute {
            EXECUTE
        } else {
            ABORTED
        };
        before_publish();
        self.decision.store(phase, Release);
        result
    }

    #[cfg(test)]
    pub(crate) fn committed_execute(&self) -> bool {
        self.decision.load(Acquire) == EXECUTE
    }

    pub(crate) fn acquire(
        &self,
        failure: &AtomicU32,
        mut within: impl FnMut() -> bool,
    ) -> Decision {
        while within() {
            match self.decision.load(Acquire) {
                EXECUTE if within() => {
                    return if failure.load(Acquire) == 0 {
                        Decision::Execute
                    } else {
                        Decision::Observed
                    }
                }
                EXECUTE => break,
                ABORTED => return Decision::Observed,
                _ if failure.load(Acquire) != 0 => return Decision::Observed,
                _ => core::hint::spin_loop(),
            }
        }
        expire(failure)
    }
}

// Concurrent local deadlines compete for one diagnostic. Non-deadline
// terminal faults remain independent. Exhausted reservations still stop
// every owner without attributing a deadline that did not win the claim.
fn expire(failure: &AtomicU32) -> Decision {
    for _ in 0..16 {
        match failure.compare_exchange_weak(0, 1, core::sync::atomic::Ordering::AcqRel, Acquire) {
            Ok(_) => return Decision::Expired,
            Err(0) => {}
            Err(_) => return Decision::Observed,
        }
    }
    failure.store(1, Release);
    Decision::Observed
}
