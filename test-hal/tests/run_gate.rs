//! Same gate as the board, with deterministic fault ordering.
#[path = "../../bsp-qemu-virt/src/run_gate.rs"]
mod protocol;
use protocol::{Decision, Gate};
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
            assert_eq!(gate.acquire(&failed, || false), Decision::Expired);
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
        assert_eq!(
            gate.acquire(&failed, || true),
            if case == 4 {
                Decision::Execute
            } else {
                Decision::Observed
            }
        );
        assert_eq!(failed.load(Acquire), u32::from(case != 4));
        failed.store(1, Release);
        assert_eq!(gate.acquire(&failed, || true), Decision::Observed);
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
        assert_eq!(
            gate.acquire(&failure, || one_sample.next().is_some()),
            if coordinator_expires {
                Decision::Observed
            } else {
                Decision::Expired
            }
        );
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
    assert_eq!(gate.acquire(&failure, || true), Decision::Observed);
}

#[test]
fn only_the_originating_deadline_records_a_new_failure() {
    let gate = Gate::new();
    let failure = AtomicU32::new(0);
    assert_eq!(gate.decide(2, &failure, || false, || {}), Decision::Expired);
    assert_eq!(gate.acquire(&failure, || false), Decision::Observed);
    assert_eq!(gate.acquire(&failure, || true), Decision::Observed);
}

#[test]
fn racing_setup_deadlines_share_one_diagnostic() {
    let gate = Gate::new();
    let failed = AtomicU32::new(0);
    let start = std::sync::Barrier::new(2);
    let expire = || {
        start.wait();
        false
    };
    let (primary, peer) = std::thread::scope(|threads| {
        let other = threads.spawn(|| gate.acquire(&failed, expire));
        (
            gate.decide(2, &failed, expire, || {}),
            other.join().unwrap(),
        )
    });
    assert!(matches!(
        (primary, peer),
        (Decision::Expired, Decision::Observed) | (Decision::Observed, Decision::Expired)
    ));
    assert_eq!(failed.load(Acquire), 1);
    assert!(!gate.committed_execute());
}
