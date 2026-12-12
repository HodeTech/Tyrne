//! ADR-0054. Fixed membership, one controller and one writer per row.
//! An already admitted owner retains its lease through closure. The
//! controller must still collect that owner's exact post-access report.
use core::sync::atomic::{
    AtomicU32,
    Ordering::{AcqRel, Acquire, Release},
};

pub(crate) const RELEASED: u32 = 2;
pub(crate) const ABORTED: u32 = 1;

pub(crate) struct Gate {
    request: AtomicU32,
    open: AtomicU32,
    leases: [AtomicU32; 4],
    reports: [AtomicU32; 4],
}

impl Gate {
    pub(crate) const fn new() -> Self {
        Self {
            request: AtomicU32::new(0),
            open: AtomicU32::new(0),
            leases: [const { AtomicU32::new(0) }; 4],
            reports: [const { AtomicU32::new(0) }; 4],
        }
    }

    pub(crate) fn epoch(&self) -> u32 {
        self.request.load(Acquire)
    }

    pub(crate) fn complete(&self, epoch: u32, n: usize) -> bool {
        (1..=4).contains(&n)
            && self.epoch() == epoch
            && self.reports[..n].iter().all(|r| r.load(Acquire) == epoch)
    }

    pub(crate) fn closed(&self, epoch: u32, n: usize) -> bool {
        self.open.load(Acquire) == 0 && self.complete(epoch, n)
    }

    // Controller only. Metadata stores precede this publication.
    pub(crate) fn issue(&self, n: usize, access: bool) -> Option<u32> {
        let old = self.epoch();
        if !self.closed(old, n) {
            return None;
        }
        let next = old.checked_add(1)?;
        if access {
            self.open.store(next, Release);
        }
        self.request.store(next, Release);
        Some(next)
    }

    pub(crate) fn close(&self, epoch: u32) -> bool {
        if epoch == 0 || self.open.load(Acquire) != epoch {
            return false;
        }
        self.open.store(0, Release);
        true
    }

    pub(crate) fn admitting(&self, epoch: u32) -> bool {
        epoch != 0 && self.epoch() == epoch && self.open.load(Acquire) == epoch
    }

    // These operations take the physical executing index, never a target.
    pub(crate) fn next(&self, id: usize) -> Option<u32> {
        let epoch = self.epoch();
        (self.reports.get(id)?.load(Acquire).checked_add(1)? == epoch).then_some(epoch)
    }

    pub(crate) fn enter(&self, id: usize, epoch: u32) -> bool {
        if self.next(id) != Some(epoch)
            || self.leases[id].load(Acquire) != 0
            || !self.admitting(epoch)
        {
            return false;
        }
        self.leases[id].store(epoch, Release);
        true
    }

    pub(crate) fn holds(&self, id: usize, epoch: u32) -> bool {
        self.next(id) == Some(epoch) && self.leases[id].load(Acquire) == epoch
    }

    // Caller completes the architecture-specific drain before reporting.
    pub(crate) fn report(&self, id: usize, epoch: u32) -> bool {
        if self.next(id) != Some(epoch) {
            return false;
        }
        self.leases[id].store(0, Release);
        self.reports[id].store(epoch, Release);
        true
    }
}

// The stackless failure tail can only write ABORTED. Never overwrite
// that terminal decision with a late application release.
pub(crate) fn release(word: &AtomicU32, mut within: impl FnMut() -> bool) -> u32 {
    while within() {
        match word.compare_exchange_weak(0, RELEASED, AcqRel, Acquire) {
            Ok(_) => return RELEASED,
            Err(0) => core::hint::spin_loop(),
            Err(ABORTED) => return ABORTED,
            Err(_) => break,
        }
    }
    // A peer can abort in the final budget check. Preserve its cause.
    if word.load(Acquire) == ABORTED {
        ABORTED
    } else {
        0
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "fixed valid command fixtures")]
mod tests {
    use super::*;

    #[test]
    fn entry_closure_and_delayed_reports() {
        for n in 2..=4 {
            for last in 0..n {
                for passed in [false, true] {
                    let gate = Gate::new();
                    let old = gate.issue(n, true).unwrap();
                    assert!(gate.admitting(old));
                    if passed {
                        assert!(gate.enter(last, old));
                        assert!(!gate.enter(last, old));
                    }
                    for id in (0..n).filter(|id| *id != last) {
                        assert!(gate.enter(id, old));
                        assert!(gate.report(id, old));
                        assert!(!gate.enter(id, old));
                    }
                    assert!(gate.close(old));
                    assert!(!gate.enter(last, old));
                    assert_eq!(gate.holds(last, old), passed);
                    assert!(!gate.closed(old, n));
                    assert_eq!(gate.issue(n, false), None);
                    // The in-flight access, if any, is still entitled
                    // to the old bytes until this exact report.
                    assert!(!gate.report(last, old + 1));
                    assert!(gate.report(last, old));
                    assert!(!gate.report(last, old));
                    assert!(gate.closed(old, n));
                    assert!(!gate.holds(last, old));
                    let sync = gate.issue(n, false).unwrap();
                    for id in 0..n {
                        assert!(!gate.enter(id, sync));
                        assert!(!gate.report(id, old));
                        assert!(!gate.closed(sync, n));
                        assert!(gate.report(id, sync));
                    }
                    assert!(gate.closed(sync, n));
                    let new = gate.issue(n, true).unwrap();
                    assert!(!gate.enter(last, old));
                    assert!(gate.enter(last, new));
                }
            }
        }
    }

    #[test]
    fn no_wrap_or_release_over_abort() {
        let gate = Gate::new();
        assert_eq!(gate.issue(0, true), None);
        assert_eq!(gate.issue(5, true), None);
        gate.request.store(u32::MAX, Release);
        gate.reports[0].store(u32::MAX, Release);
        assert_eq!(gate.issue(1, true), None);
        let handoff = AtomicU32::new(0);
        assert_eq!(release(&handoff, || false), 0);
        assert_eq!(release(&handoff, || true), RELEASED);
        handoff.store(ABORTED, Release);
        assert_eq!(release(&handoff, || true), ABORTED);
        assert_eq!(handoff.load(Acquire), ABORTED);
        let cutoff = AtomicU32::new(0);
        assert_eq!(
            release(&cutoff, || {
                cutoff.store(ABORTED, Release);
                false
            }),
            ABORTED
        );
        let aborted = AtomicU32::new(0);
        assert_eq!(
            release(&aborted, || {
                aborted.store(ABORTED, Release);
                true
            }),
            ABORTED
        );
    }
}
