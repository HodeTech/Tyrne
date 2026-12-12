//! ADR-0053. Owner-local scheduling observations, independent of SGI count.
use core::sync::atomic::{
    AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub(crate) enum Signal {
    Work = 1,
    Stop = 2,
    Probe = 3,
}

impl Signal {
    pub(crate) fn directed(self, source: usize, target: usize, count: usize) -> Option<u32> {
        if !(2..=4).contains(&count)
            || source >= count
            || target >= count
            || source == target
            || self == Self::Stop
        {
            return None;
        }
        Some((1 << (16 + target)) | self as u32)
    }

    pub(crate) fn receive(id: u32, source: usize, target: usize, count: usize) -> Option<Self> {
        if !(2..=4).contains(&count) || source >= count || target >= count || source == target {
            return None;
        }
        match id {
            1 => Some(Self::Work),
            2 => Some(Self::Stop),
            3 => Some(Self::Probe),
            _ => None,
        }
    }
}

// Only a committed operation can request notification. The callback runs
// after the shared guard drops and the original IRQ mask is restored.
pub(crate) fn try_commit<T, R>(
    lock: &tyrne_kernel::sync::IrqLock<T>,
    cpu: &impl tyrne_hal::Cpu,
    commit: impl FnOnce(&mut T) -> (R, Option<tyrne_kernel::ipc::pinned::Owner>),
    notify: impl FnOnce(tyrne_kernel::ipc::pinned::Owner),
) -> Result<R, tyrne_kernel::sync::Busy> {
    let (result, destination) = lock.try_with(cpu, commit)?;
    if let Some(target) = destination {
        notify(target);
    }
    Ok(result)
}

pub(crate) struct Version(AtomicU64);

impl Version {
    pub(crate) const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    // The single IPC transaction lock serializes all writers and the
    // initial sample of a deferred yield. No implicit exclusive retry.
    pub(crate) fn publish(&self) -> Option<()> {
        let next = self.0.load(Relaxed).checked_add(1)?;
        self.0.store(next, Release);
        Some(())
    }

    pub(crate) fn sample(&self) -> u64 {
        self.0.load(Acquire)
    }

    // Only the local owner mutates the saved sample. Leave no stale
    // wake after timeout, duplicate SGI or repeated polling.
    pub(crate) fn take(&self, deferred: &mut Option<u64>, tick: bool) -> bool {
        if deferred.is_some_and(|saved| tick || self.sample() != saved) {
            *deferred = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{Signal, Version};
    use core::sync::atomic::Ordering;

    #[test]
    fn delivery_and_idle_interleavings() {
        // Before the protected inspection, after unlock but before
        // suspension, before idle poll, after poll, or during WFI.
        for at in 0..5 {
            let version = Version::new();
            let mut saved = None;
            let mut wakes = 0;
            for point in 0..5 {
                if point == at {
                    assert_eq!(version.publish(), Some(()));
                }
                if point == 0 && at != 0 {
                    saved = Some(version.sample());
                }
                if point == 2 || point == 4 {
                    wakes += usize::from(version.take(&mut saved, false));
                }
            }
            assert_eq!(wakes, usize::from(at != 0));
            assert_eq!(saved, None);
            assert!(!version.take(&mut saved, true));
            saved = Some(version.sample());
            assert!(!version.take(&mut saved, false));
            assert!(version.take(&mut saved, true));
            saved = Some(version.sample());
            assert_eq!(version.publish(), Some(()));
            assert_eq!(version.publish(), Some(()));
            assert!(version.take(&mut saved, false));
            assert!(!version.take(&mut saved, false));
            version.0.store(u64::MAX, Ordering::Relaxed);
            assert_eq!(version.publish(), None);
            assert_eq!(version.sample(), u64::MAX);
        }
    }

    #[test]
    fn directed_signals_require_distinct_online_interfaces() {
        for count in [0, 1, 2, 3, 4, 5, usize::MAX] {
            for source in [0, 1, 2, 3, 4, usize::MAX] {
                for target in [0, 1, 2, 3, 4, usize::MAX] {
                    let valid = (2..=4).contains(&count)
                        && source < count
                        && target < count
                        && source != target;
                    for signal in [Signal::Work, Signal::Stop, Signal::Probe] {
                        assert_eq!(
                            Signal::receive(signal as u32, source, target, count),
                            valid.then_some(signal)
                        );
                        let expected = (valid && signal != Signal::Stop)
                            .then(|| (1 << (16 + target)) | signal as u32);
                        assert_eq!(signal.directed(source, target, count), expected);
                    }
                }
            }
        }
        for id in [0, 4, 15, 27, 1020, 1021, 1022, 1023] {
            assert_eq!(Signal::receive(id, 1, 0, 2), None);
        }
    }
}
