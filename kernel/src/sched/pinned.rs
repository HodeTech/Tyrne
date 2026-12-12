//! Owner-local round robin for complete exception returns (ADR-0052).
//! A slot is its own queue membership. It can never be enqueued twice.

#[derive(Clone, Copy, Eq, PartialEq)]
enum State {
    Unused,
    Ready,
    Running,
    Blocked,
    Retired,
}

/// What the current task did at the masked safe point.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Transition {
    /// The running task is resumable after a timer or explicit yield.
    Rotate,
    /// The task has explicitly suspended until its owner publishes work.
    Block,
    /// Terminal for the lifetime of the registration.
    Exit,
}

/// Fixed local slots. The idle continuation is outside this set.
pub struct RoundRobin<const N: usize> {
    slots: [State; N],
    next: usize,
    current: Option<usize>,
}

impl<const N: usize> RoundRobin<N> {
    /// Admit the first `count` registrations, rejecting excess capacity.
    #[must_use]
    pub fn new(count: usize) -> Option<Self> {
        let mut slots = [State::Unused; N];
        slots.get_mut(..count)?.fill(State::Ready);
        Some(Self {
            slots,
            next: 0,
            current: None,
        })
    }

    /// Running slot, or idle.
    #[must_use]
    pub const fn current(&self) -> Option<usize> {
        self.current
    }

    /// Pick from idle or continue the already selected slot.
    pub fn select(&mut self) -> Option<usize> {
        if self.current.is_none() {
            for _ in 0..N {
                let index = self.next;
                self.next = index.wrapping_add(1);
                if self.next == N {
                    self.next = 0;
                }
                if self.slots[index] == State::Ready {
                    self.slots[index] = State::Running;
                    self.current = Some(index);
                    break;
                }
            }
        }
        self.current
    }

    /// Commit a state transition only for the selected slot. Selection
    /// subsequently starts at its successor, even after block or exit.
    #[must_use]
    pub fn finish(&mut self, index: usize, event: Transition) -> bool {
        if self.current != Some(index) {
            return false;
        }
        self.current = None;
        self.slots[index] = match event {
            Transition::Rotate => State::Ready,
            Transition::Block => State::Blocked,
            Transition::Exit => State::Retired,
        };
        true
    }

    /// Only the owner applies a verified wake. Duplicates are inert.
    #[must_use]
    pub fn wake(&mut self, index: usize) -> bool {
        if let Some(slot @ State::Blocked) = self.slots.get_mut(index) {
            *slot = State::Ready;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "bounded test fixtures")]
mod tests {
    use super::{
        RoundRobin,
        Transition::{Block, Exit, Rotate},
    };

    #[test]
    fn pending_work_survives_each_masked_sleep_boundary() {
        // The owner alone can modify the ready set. A remote signal
        // remains pending until an enabled interrupt reaches the owner.
        for publish_at in 0..3 {
            let mut local = RoundRobin::<1>::new(1).unwrap();
            assert_eq!(local.select(), Some(0));
            assert!(local.finish(0, Block));
            let mut signalled = false;
            for boundary in 0..3 {
                if boundary == publish_at {
                    signalled = true;
                }
                if boundary == 0 {
                    if signalled {
                        assert!(local.wake(0));
                    }
                    if local.select().is_some() {
                        break;
                    }
                }
                // Publication between the check and WFI or while
                // sleeping wakes the masked boundary before recheck.
                if boundary == 2 && signalled {
                    assert!(local.wake(0));
                }
            }
            assert_eq!(local.select(), Some(0));
            assert!(!local.wake(0));
            assert!(local.finish(0, Exit));
            assert_eq!(local.select(), None);
        }
    }

    #[test]
    fn cursor_survives_exit_and_interleaved_wakes() {
        assert!(RoundRobin::<3>::new(4).is_none());
        assert_eq!(RoundRobin::<0>::new(0).unwrap().select(), None);
        let mut ready = RoundRobin::<4>::new(3).unwrap();
        assert_eq!(ready.select(), Some(0));
        assert!(!ready.finish(1, Exit));
        assert_eq!(ready.select(), Some(0));
        assert!(ready.finish(0, Block));
        assert_eq!(ready.select(), Some(1));
        assert!(ready.wake(0));
        assert!(!ready.wake(0));
        assert!(ready.finish(1, Exit));
        assert!(!ready.wake(1));
        assert!(!ready.wake(3));
        assert!(!ready.wake(4));
        for _ in 0..10 {
            assert_eq!(ready.select(), Some(2));
            assert!(ready.finish(2, Rotate));
            assert_eq!(ready.select(), Some(0));
            assert!(ready.finish(0, Rotate));
        }
        assert_eq!(ready.select(), Some(2));
        assert!(ready.finish(2, Exit));
        assert_eq!(ready.select(), Some(0));
        assert!(ready.finish(0, Block));
        assert_eq!(ready.select(), None);
        assert!(ready.wake(0));
        assert_eq!(ready.select(), Some(0));
        assert!(ready.finish(0, Exit));
        assert_eq!(ready.select(), None);
    }
}
