// Only in disposable exports. Fault probes retain their scratch pages
// and masked run stack through terminal acknowledgement.
// SAFETY: Only this disposable image exports the immutable mode marker.
// The stopped observer requires a unique linked name. Audit: UNSAFE-2026-0048.
#[unsafe(no_mangle)]
static TYRNE_PRIVATE: [u8; 16] = *b"TYRNE_MEM_PROOF\0";
// SAFETY: Only this disposable image exports the disjoint atomic witnesses.
// The stopped observer requires a unique linked name. Audit: UNSAFE-2026-0048.
#[unsafe(no_mangle)]
static TYRNE_PROOF: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
const PROBE: u32 = 11;

fn case() -> u8 {
    core::hint::black_box(&TYRNE_PRIVATE)[15]
}

fn witness(slot: usize, value: u32) {
    TYRNE_PROOF[slot].store(value, Release);
}

pub(super) fn descriptor_for(root: PhysFrame, va: VirtAddr, flags: MappingFlags) -> MappingFlags {
    if case() == 5
        && GENERATION.load(Acquire) == 1
        && ROOT.load(Acquire) == root.as_usize()
        && va == VA
        && flags == MappingFlags::USER
    {
        flags | MappingFlags::WRITE
    } else {
        flags
    }
}

// SAFETY: The only callers are masked at EL1. These single aligned
// accesses reach the owned word or trap to the nonreturning fault
// vector. Separate symbols pin exact fault PCs. AT alone cannot prove
// that a cached entry is gone. Audit: UNSAFE-2026-0048.
core::arch::global_asm!(
    ".section .text, \"ax\"",
    ".global tyrne_proof_read",
    "tyrne_proof_read:",
    "ldr x0, [x0]",
    "ret",
    ".global tyrne_proof_write",
    "tyrne_proof_write:",
    "str x1, [x0]",
    "ret",
);

// SAFETY: These functions use the C ABI with no other side effects
// on return. No Rust equivalent to a precisely labelled faulting
// instruction. Audit: UNSAFE-2026-0048.
unsafe extern "C" {
    fn tyrne_proof_read(va: usize) -> u64;
    fn tyrne_proof_write(va: usize, value: u64);
}

fn control(here: &Local) {
    if here.id() != 1 {
        return;
    }
    require(installed(ROOT.load(Acquire)));
    require(GENERATION.load(Acquire) == 1 && TYRNE_MEMORY[1][7].load(Acquire) == 1);
    witness(0, case().into());
    let old = DATA.load(Acquire);
    // SAFETY: Sole peer probe before make, or after the same-PA
    // downgrade. The writer waits with all allocations retained.
    // A pending invalidation can only observe the primed initialized
    // old word. No portable low access. Audit: UNSAFE-2026-0048.
    unsafe {
        if case() == 3 {
            tyrne_proof_write(VA.0, old);
        } else if tyrne_proof_read(VA.0) == old {
            witness(1, 1);
        }
    }
    fail()
}

fn pending(here: &Local, permit: Permit, completed: bool) {
    if permit.role == Role::Unmap
        && WRITABLE.load(Acquire) == 1
        && matches!((case(), completed), (1, false) | (2, true))
    {
        if !completed {
            // SAFETY: Run identical barrier and remote SYNC steps on the
            // primed scratch pages, withholding only the writer's TLBI.
            // The observation must terminate. No make or reuse follows.
            // A Rust fence cannot order walks. Audit: UNSAFE-2026-0047.
            unsafe { asm!("dsb ish", "nop", "dsb ish", "isb", options(nostack)) }
            round(here, SYNC);
        }
        round(here, PROBE);
        fail();
    }
}

fn delay(here: &Local, op: u32, epoch: u32) {
    if here.id() == 1 && op == SYNC && epoch == 12 && matches!(case(), 6 | 7) {
        witness(0, case().into());
        let hz = CPU.get(here).frequency_hz();
        let start = count();
        if case() == 7 {
            // The real controller's ordinary deadline must fire first.
            for _ in 0..2 {
                let mut within = budget(hz);
                while within() {
                    stop_check();
                }
            }
            fail();
        }
        wait(here, || count().wrapping_sub(start) >= hz / 4);
        witness(1, 1);
    }
}

fn before_release(hz: u64) {
    if case() == 8 {
        witness(2, 1);
        // Force an already published abort into the real controller CAS.
        let mut within = budget(hz);
        while TYRNE_HANDOFF.load(Acquire) == 0 {
            require(within());
        }
        witness(1, 1);
    }
}

fn last_report(here: &Local) {
    if here.id() == 1 && case() == 8 {
        witness(0, case().into());
        wait(here, || TYRNE_PROOF[2].load(Acquire) == 1);
        fail()
    }
}

pub(crate) fn after_release() {
    if case() == 9 && Local::admitted().id() == 1 {
        require(TYRNE_HANDOFF.load(Acquire) == RELEASED);
        witness(0, case().into());
        witness(1, 1);
        fail()
    }
}

fn stale(old: &Space) {
    if case() == 10 {
        require(installed(empty_root()) && ROOT.load(Acquire) == old.root.as_usize());
        witness(0, case().into());
        Driver::new().activate(old);
        witness(1, 1);
        fail()
    }
}

fn closing(here: &Local, epoch: u32) {
    if case() == 11 {
        let op = OP.load(Acquire);
        require(here.id() == 1 && !GATE.complete(epoch, members()));
        require(GATE.holds(1, epoch) == (op != BEFORE));
        require(installed(if matches!(op, BEFORE | AFTER) {
            empty_root()
        } else {
            ROOT.load(Acquire)
        }));
        if op == COPY {
            require(LOOKUPS.load(Acquire) == 2);
        }
        witness(0, case().into());
        witness(1, epoch);
        let start = count();
        let duration = CPU.get(here).frequency_hz() / 5;
        wait(here, || count().wrapping_sub(start) >= duration);
        require(GATE.next(1) == Some(epoch) && !GATE.closed(epoch, members()));
        witness(2, epoch);
    }
}

// The second tree owns an unused, initialized page with identical data.
// No aliasing mapping or incompatible access exists before permanent stop.
static ALTERNATE: AtomicUsize = AtomicUsize::new(0);

pub(super) fn backing(root: PhysFrame, va: VirtAddr, pa: PhysFrame) -> PhysFrame {
    if case() == 12
        && GENERATION.load(Acquire) == 1
        && ROOT.load(Acquire) == root.as_usize()
        && va == VA
        && DATA.load(Acquire) == 0xaabb_ccdd
    {
        let other = frame(ALTERNATE.load(Acquire));
        require(other != pa && other.as_usize() != 0);
        return other;
    }
    pa
}

pub(super) fn rejected() {
    if case() == 10 && installed(empty_root()) {
        witness(2, 1);
    }
}

use tyrne_kernel::mm::address_space::WRONG_TARGET;

fn mismatch(root: usize) {
    if case() == 13 {
        WRONG_TARGET.store(root, Release);
    }
}

pub(super) fn recovery() {
    if WRONG_TARGET.load(Acquire) != 0 {
        witness(0, case().into());
        let count = TYRNE_PROOF[1].load(Relaxed);
        witness(1, count + 1);
        witness(2, GATE.epoch());
    }
}

fn await_abort(permit: Permit) {
    if case() == 14 && permit.epoch == 11 && permit.role == Role::Unmap {
        // Force a peer abort between the controller's prior stop check
        // and the real authorization load. Only CPU 1 may claim cause.
        witness(0, 14);
        let mut within = budget(CPU.get(&require_primary()).frequency_hz());
        while TYRNE_HANDOFF.load(Acquire) == 0 {
            require(within());
        }
        witness(1, 1);
    }
}

fn abort_writer(here: &Local, epoch: u32) {
    if case() == 14 && here.id() == 1 && epoch == 11 {
        wait(here, || TYRNE_PROOF[0].load(Acquire) == 14);
        witness(2, 1);
        fail()
    }
}
