//! Same gate as the board, with deterministic fault ordering.
#[path = "../../bsp-qemu-virt/src/run_gate.rs"]
mod protocol;
use protocol::Gate;
use std::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Release},
};

#[test]
fn missing_late_and_post_cutoff_reports_never_admit_failed_execution() {
    for case in 0..5 {
        let gate = Gate::new();
        let failed = AtomicU32::new(0);
        gate.publish(0);
        if case != 0 {
            gate.publish(1);
        }
        if case == 1 {
            failed.store(1, Release);
        }
        if case == 2 {
            assert!(!gate.acquire(&failed, || false));
        }
        let mut budget = 0..3;
        gate.decide(
            2,
            &failed,
            || budget.next().is_some(),
            || {
                if case == 3 {
                    failed.store(1, Release);
                }
            },
        );
        if case == 0 {
            gate.publish(1);
        }
        assert_eq!(gate.committed_execute(), case >= 3);
        assert_eq!(gate.acquire(&failed, || true), case == 4);
        assert_eq!(failed.load(Acquire), u32::from(case != 4));
        failed.store(1, Release);
        assert!(!gate.acquire(&failed, || true));
    }
}

#[test]
fn expiry_during_the_final_acquire_rejects_both_sides_of_setup() {
    for coordinator_expires in [true, false] {
        let gate = Gate::new();
        let failure = AtomicU32::new(0);
        let mut first = true;
        gate.decide(
            1,
            &failure,
            || {
                // The report arrives just after the initial time sample.
                if first {
                    first = false;
                    gate.publish(0);
                    true
                } else {
                    !coordinator_expires
                }
            },
            || {},
        );
        assert_eq!(gate.committed_execute(), !coordinator_expires);
        let mut one_sample = 0..1;
        assert!(!gate.acquire(&failure, || one_sample.next().is_some()));
        assert_eq!(failure.load(Acquire), 1);
    }
}

#[test]
fn failure_after_collecting_the_last_ready_precedes_the_decision() {
    let gate = Gate::new();
    let failure = AtomicU32::new(0);
    gate.publish(0);
    let mut first = true;
    gate.decide(
        1,
        &failure,
        || {
            // Second counter observation follows the final Ready acquire.
            if !first {
                failure.store(1, Release);
            }
            first = false;
            true
        },
        || {},
    );
    assert!(!gate.committed_execute());
    assert!(!gate.acquire(&failure, || true));
}
