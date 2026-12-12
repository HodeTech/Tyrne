//! ADR-0052. One writer per report. CPU 0 alone commits the phase.
use core::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Release},
};

const EXECUTE: u32 = 1;
const ABORTED: u32 = 2;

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
    ) {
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
        let phase = if complete && failure.load(Acquire) == 0 {
            EXECUTE
        } else {
            ABORTED
        };
        before_publish();
        self.decision.store(phase, Release);
    }

    #[cfg(test)]
    pub(crate) fn committed_execute(&self) -> bool {
        self.decision.load(Acquire) == EXECUTE
    }

    pub(crate) fn acquire(&self, failure: &AtomicU32, mut within: impl FnMut() -> bool) -> bool {
        while within() {
            match self.decision.load(Acquire) {
                EXECUTE if within() => return failure.load(Acquire) == 0,
                EXECUTE | ABORTED => break,
                _ if failure.load(Acquire) != 0 => break,
                _ => core::hint::spin_loop(),
            }
        }
        failure.store(1, Release);
        false
    }
}
