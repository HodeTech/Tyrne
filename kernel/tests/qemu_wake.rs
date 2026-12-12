//! Same delivery and target selection as the live QEMU run mode.
#[path = "../../bsp-qemu-virt/src/wake.rs"]
mod wake;

use tyrne_kernel::{
    cap::CapabilityTable,
    ipc::{
        pinned::{Owner, PinnedIpc},
        Message, RecvOutcome, SendOutcome,
    },
    mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE,
    obj::{task::create_task, Task, TaskArena},
    sched::pinned::{RoundRobin, Transition},
};
use wake::{Signal, Version};

// No poll once asleep until an enabled pending SGI is consumed.
fn after_wfi(pending: &mut bool, version: &Version, saved: &mut Option<u64>) -> bool {
    if !core::mem::take(pending) {
        return false;
    }
    assert_eq!(Signal::receive(1, 0, 1, 2), Some(Signal::Work));
    version.take(saved, false)
}

#[test]
#[allow(clippy::unwrap_used, reason = "fixed-capacity test fixture")]
fn commit_and_notify_straddle_every_idle_boundary() {
    // Commit and SGI publication are distinct events. A delayed SGI
    // cannot wake a later registration that sampled the new version.
    for commit in 0..6 {
        // Steps 4 and 5 surround WFI. Step 6 withholds the SGI.
        for notify in commit..=6 {
            let mut tasks = TaskArena::default();
            let owner = Owner {
                cpu: 1,
                task: create_task(&mut tasks, Task::new(7, BOOTSTRAP_ADDRESS_SPACE_HANDLE))
                    .unwrap(),
            };
            let mut ipc = PinnedIpc::default();
            let (mut tx, mut rx) = (CapabilityTable::new(), CapabilityTable::new());
            let (send, recv) = ipc.grant(&mut tx, &mut rx, owner).unwrap();
            assert_eq!(ipc.recv(owner, recv, &mut rx), Ok(RecvOutcome::Pending));
            let version = Version::new();
            let mut local = RoundRobin::<1>::new(1).unwrap();
            assert_eq!(local.select(), Some(0));
            let (mut saved, mut interrupted, mut wakes) = (None, false, 0);
            for step in 0..6 {
                if step == commit {
                    let result = ipc.send(send, &mut tx, Message::default(), None);
                    assert_eq!(result, Ok((SendOutcome::Delivered, owner)));
                    version.publish().unwrap();
                }
                interrupted |= step == notify;
                match step {
                    0 => saved = ipc.can_defer(owner).then(|| version.sample()),
                    1 => {
                        let event = if saved.is_some() {
                            Transition::Block
                        } else {
                            Transition::Rotate
                        };
                        assert!(local.finish(0, event));
                    }
                    2..=5 => {
                        // Poll at selection and the final masked check.
                        // After that, only an actual enabled pending
                        // signal allows another poll. No timer rescue.
                        let eligible = if step < 4 {
                            version.take(&mut saved, false)
                        } else {
                            local.current().is_none()
                                && after_wfi(&mut interrupted, &version, &mut saved)
                        };
                        if eligible {
                            assert!(local.wake(0));
                            wakes += 1;
                        }
                        let via_poll = commit <= step && commit <= 3;
                        let via_sgi = step >= 4 && notify <= step;
                        assert_eq!(local.select(), (via_poll || via_sgi).then_some(0));
                    }
                    _ => unreachable!(),
                }
            }
            if commit > 3 && notify == 6 {
                assert_eq!(local.current(), None);
                assert!(saved.is_some());
                assert_eq!(wakes, 0);
                continue;
            }
            assert_eq!(local.current(), Some(0));
            assert_eq!(wakes, usize::from(commit != 0));
            assert!(matches!(
                ipc.recv(owner, recv, &mut rx),
                Ok(RecvOutcome::Received { .. })
            ));
            assert_eq!(ipc.recv(owner, recv, &mut rx), Ok(RecvOutcome::Pending));
            assert!(ipc.can_defer(owner));
            saved = Some(version.sample());
            assert!(local.finish(0, Transition::Block));
            // A delayed or duplicate signal from the prior delivery
            // cannot release this new wait. Only the next tick may do so.
            interrupted = true;
            assert!(!after_wfi(&mut interrupted, &version, &mut saved));
            assert!(!interrupted && saved.is_some());
            assert_eq!(local.select(), None);
            assert!(version.take(&mut saved, true) && local.wake(0));
            assert_eq!(local.select(), Some(0));
            assert!(!local.wake(0) && !version.take(&mut saved, true));
        }
    }
}

// Even without an owner, eight weak reservations can all fail spuriously.
// Retry admission only. Busy guarantees the operation did not run. A real
// exclusion failure still fails the test after a finite number of probes.
fn expect_admission(mut attempt: impl FnMut() -> Result<(), tyrne_kernel::sync::Busy>) {
    for _ in 0..128 {
        if attempt().is_ok() {
            return;
        }
        std::thread::yield_now();
    }
    panic!("uncontended transaction never admitted");
}

#[test]
#[allow(
    clippy::unwrap_used,
    reason = "bounded host transaction and known controller"
)]
fn notification_follows_unlocked_publication() {
    use tyrne_hal::{IrqController, IrqNumber};
    use tyrne_kernel::sync::IrqLock;
    use tyrne_test_hal::{FakeCpu, FakeIrqController};

    let cpu = FakeCpu::new();
    let peer = FakeCpu::with_core_id(1);
    let gic = FakeIrqController::new();
    let mut tasks = TaskArena::default();
    let owner = Owner {
        cpu: 1,
        task: create_task(&mut tasks, Task::new(7, BOOTSTRAP_ADDRESS_SPACE_HANDLE)).unwrap(),
    };
    let mut domain = PinnedIpc::default();
    let (mut tx, mut rx) = (CapabilityTable::new(), CapabilityTable::new());
    let (send, recv) = domain.grant(&mut tx, &mut rx, owner).unwrap();
    assert_eq!(domain.recv(owner, recv, &mut rx), Ok(RecvOutcome::Pending));
    let domain = IrqLock::new(domain);
    let version = Version::new();
    let mut saved = Some(version.sample());
    let work = IrqNumber(Signal::Work as u32);
    gic.enable(work);
    expect_admission(|| {
        wake::try_commit(
            &domain,
            &cpu,
            |locked| {
                assert!(!cpu.irqs_enabled());
                let (outcome, target) = locked
                    .send(send, &mut tx, Message::default(), None)
                    .unwrap();
                assert_eq!(outcome, SendOutcome::Delivered);
                version.publish().unwrap();
                assert!(domain.try_with(&peer, |_| ()).is_err());
                assert_eq!(gic.pending_count(), 0);
                ((), Some(target))
            },
            |target| {
                assert!(cpu.irqs_enabled());
                expect_admission(|| domain.try_with(&peer, |_| ()));
                assert_ne!(saved, Some(version.sample()));
                assert_eq!(Signal::Work.directed(0, target.cpu, 2), Some(0x20001));
                gic.inject(work);
            },
        )
    });
    let ack = gic.acknowledge().unwrap();
    assert_eq!(ack.line(), work);
    gic.end_of_interrupt(ack);
    assert!(version.take(&mut saved, false));
    expect_admission(|| {
        domain.try_with(&peer, |locked| {
            assert!(matches!(
                locked.recv(owner, recv, &mut rx),
                Ok(RecvOutcome::Received { .. })
            ));
            assert!(locked.retire(owner));
        })
    });
    assert_eq!(gic.eoi_history(), vec![work]);
}
