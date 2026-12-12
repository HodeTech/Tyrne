// Included only in disposable test-remote-ipc.py exports. One immutable
// mode byte per ELF. The witness words are disjoint from application state.
// SAFETY: Only this disposable image exports the immutable mode marker.
// The stopped observer requires a unique linked name. Audit: UNSAFE-2026-0045.
#[unsafe(no_mangle)]
static TYRNE_PRIVATE: [u8; 16] = *b"TYRNE_IPC_PROOF\0";
// SAFETY: Only this disposable image exports the disjoint atomic witnesses.
// The stopped observer requires a unique linked name. Audit: UNSAFE-2026-0045.
#[unsafe(no_mangle)]
static TYRNE_PROOF: [AtomicU32; 6] = [const { AtomicU32::new(0) }; 6];

pub(crate) fn case() -> u8 {
    core::hint::black_box(&TYRNE_PRIVATE)[15]
}

fn wait(here: &Local, ready: impl Fn() -> bool) {
    let mut within = super::super::budget(CPU.get(here).frequency_hz());
    while !ready() {
        check_stop();
        require(within());
    }
}

pub(super) fn disable(here: &Local, state: &Running) {
    if !matches!(case(), 1..=5 | 11)
        || here.id() != 1
        || state.deferred[0].is_none()
        || TYRNE_REMOTE[1][6].load(Acquire) != 1
        || TYRNE_PROOF[0].load(Relaxed) != 0
    {
        return;
    }
    // SAFETY: Masked CPU 1 only, after its sole probe and before the
    // final work poll. No portable register write exists. Restore on
    // successful wake. The negative controls cannot resume this owner.
    // Audit: UNSAFE-2026-0021 and UNSAFE-2026-0045.
    unsafe { core::arch::asm!("msr cntv_ctl_el0, xzr", "isb", options(nostack)) }
    TYRNE_PROOF[0].store(1, Release);
}

// The initial malformed send must return while CPU 1 holds the lock.
// Its next valid send must encounter Busy and succeed after release.
fn before_check(here: &Local, number: u64) {
    if case() == 8 && here.id() == 0 && number == 1 {
        wait(here, || TYRNE_PROOF[0].load(Acquire) == 1);
    }
}

fn on_busy(here: &Local) -> bool {
    if case() == 8 && here.id() == 0 && TYRNE_PROOF[1].load(Relaxed) == 0 {
        require(TYRNE_REMOTE[0][0].load(Relaxed) == 1);
        TYRNE_PROOF[1].store(1, Release);
    }
    if case() == 3 && here.id() == 2 {
        TYRNE_PROOF[3].store(1, Release);
        // Force this Busy to be the last attempt. Only the real cutoff
        // check can observe the newly published failure.
        let mut within = super::super::budget(CPU.get(here).frequency_hz());
        while super::TYRNE_FAILED.load(Acquire) == 0 {
            require(within());
        }
        return true;
    }
    false
}

// Delay CPU 1's startup probe until CPU 0 is masked in the first client
// activation. It must stay pending on the failed CPU. The opposite probe
// still reaches CPU 1 before the timer-disabled sleep.
fn before_probe(here: &Local) {
    if case() == 11 && here.id() == 1 {
        wait(here, || crate::mmu::TYRNE_READBACK.load(Acquire) == 1);
    }
}
pub(super) fn before_activation(here: &Local, slot: usize) {
    if case() == 11 && here.id() == 0 && slot == CLIENT_SLOT {
        crate::mmu::TYRNE_READBACK.store(1, Release);
        wait_for_sleep(here);
    }
}

fn wait_for_sleep(here: &Local) {
    wait(here, || TYRNE_PROOF[0].load(Acquire) != 0);
    // Leave a bounded observation window outside all shared locks.
    let start = super::super::count();
    wait(here, || {
        super::super::count().wrapping_sub(start) >= CPU.get(here).frequency_hz() / 3
    });
    TYRNE_PROOF[1].store(1, Release);
}

fn before_send(here: &Local) {
    if case() == 9 && here.id() == 0 {
        wait(here, || TYRNE_REMOTE[1][4].load(Acquire) == 1);
    }
    if here.id() == 0 && (1..=5).contains(&case()) && TYRNE_PROOF[1].load(Relaxed) == 0 {
        wait_for_sleep(here);
    }
}

fn inside(here: &Local) {
    if case() == 8 && here.id() == 1 && TYRNE_PROOF[0].load(Relaxed) == 0 {
        TYRNE_PROOF[0].store(1, Release);
        wait(here, || TYRNE_PROOF[1].load(Acquire) == 1);
        TYRNE_PROOF[2].store(1, Release);
    }
    if here.id() == 0 && matches!(case(), 3 | 5) {
        TYRNE_PROOF[2].store(1, Release);
        if TYRNE_SETUP.load(Acquire) == 4 {
            // Disposable failure injection only. Handshake before
            // abandoning the domain so genuine contention is observed.
            wait(here, || TYRNE_PROOF[3].load(Acquire) != 0);
        }
        panic!("private panic while holding IPC domain");
    }
}

fn contend(here: &Local) {
    if here.id() == 2 && case() == 3 {
        wait(here, || TYRNE_PROOF[2].load(Acquire) != 0);
        transaction(here, |_| fail())
    }
}

fn after_commit(here: &Local) -> bool {
    if here.id() != 0 || !(1..=5).contains(&case()) || TYRNE_PROOF[4].load(Relaxed) != 0 {
        return true;
    }
    require(VERSIONS[1].sample() == 1);
    TYRNE_PROOF[4].store(1, Release);
    if case() == 4 {
        // SAFETY: Deliberate EL1 synchronous exception after unlocking.
        // No return. No safe call can generate this syndrome.
        // Audit: UNSAFE-2026-0045.
        unsafe { core::arch::asm!("brk #0", options(nostack, noreturn)) }
    }
    case() != 2
}

fn witness(here: &Local, tick: bool) {
    // A live snapshot could cut the next timer IAR/EOIR pair in half.
    // Count completed timer interrupts after the suppressed send and
    // hold CPU 0 under masks, outside the shared lock, for observation.
    if case() == 2 && here.id() == 0 && tick && TYRNE_PROOF[4].load(Relaxed) == 1 {
        let ticks = TYRNE_PROOF[5].load(Relaxed) + 1;
        TYRNE_PROOF[5].store(ticks, Release);
        if ticks == 4 {
            wait(here, || false);
        }
    }
}

fn resume(here: &Local, tick: bool) {
    if case() <= 5
        && here.id() == 1
        && TYRNE_PROOF[0].load(Relaxed) == 1
        && TYRNE_PROOF[5].load(Relaxed) == 0
    {
        require(case() == 1 && !tick && TYRNE_PROOF[4].load(Acquire) == 1);
        require(delivered(here) == 1 && VERSIONS[1].sample() == 1);
        super::arm(CPU.get(here).frequency_hz());
        TYRNE_PROOF[5].store(1, Release);
    }
}

pub(crate) fn late_failure() {
    if case() == 6 && TYRNE_STOP.load(Acquire) != 0 && Local::admitted().id() == 1 {
        fail();
    }
}

// Inject a real work SGI after admission but before the peer's first
// IAR. This is deliberately earlier than any allowed application send.
// Banked interfaces and one-hot targets were verified before setup.
// Audit: UNSAFE-2026-0045.
pub(crate) fn setup_signal(here: &Local, sampled: bool) {
    if case() == 10 {
        if here.id() == 0 && sampled {
            GIC.get(here).send(here, 1, Signal::Work);
            TYRNE_PROOF[0].store(1, Release);
        } else if here.id() == 1 && !sampled {
            wait(here, || TYRNE_PROOF[0].load(Acquire) == 1);
        }
    }
}
