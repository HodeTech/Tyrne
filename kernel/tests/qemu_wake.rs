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
use wake::Version;

#[test]
#[allow(clippy::unwrap_used, reason = "fixed-capacity test fixture")]
fn commit_and_notify_straddle_every_idle_boundary() {
    // Commit and SGI publication are distinct events. A delayed SGI
    // cannot wake a later registration that sampled the new version.
    for commit in 0..5 {
        for notify in commit..5 {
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
            for step in 0..5 {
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
                    2..=4 => {
                        // Masked selection, last poll, then WFI delivery.
                        if step == 4 {
                            assert!(interrupted);
                        }
                        if version.take(&mut saved, false) {
                            assert!(local.wake(0));
                            wakes += 1;
                        }
                        assert_eq!(local.select(), (commit <= step).then_some(0));
                    }
                    _ => unreachable!(),
                }
            }
            assert_eq!(wakes, usize::from(commit != 0));
            assert!(matches!(
                ipc.recv(owner, recv, &mut rx),
                Ok(RecvOutcome::Received { .. })
            ));
            assert_eq!(ipc.recv(owner, recv, &mut rx), Ok(RecvOutcome::Pending));
            assert!(ipc.can_defer(owner));
            saved = Some(version.sample());
            assert!(local.finish(0, Transition::Block));
            assert!(!version.take(&mut saved, false));
            assert_eq!(local.select(), None);
            assert!(version.take(&mut saved, true) && local.wake(0));
            assert_eq!(local.select(), Some(0));
            assert!(!local.wake(0) && !version.take(&mut saved, true));
        }
    }
}
