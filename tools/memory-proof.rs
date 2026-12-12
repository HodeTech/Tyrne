// Only in disposable exports. All probes retain the real scratch tree,
// original pages and masked run stack until terminal acknowledgement.
#[unsafe(no_mangle)]
static TYRNE_PRIVATE: [u8; 16] = *b"TYRNE_MEM_PROOF\0";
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
        // SAFETY: The same initial invalidating store in both images.
        // Publish to the primed peer before observing. A Rust atomic
        // does not order hardware table walks. Audit: UNSAFE-2026-0047.
        unsafe { asm!("dsb ish", options(nostack)) }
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
            let mut within = budget(hz * 2);
            while within() {
                stop_check();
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
    if here.id() != 1 || !matches!(case(), 8 | 9) {
        return;
    }
    witness(0, case().into());
    if case() == 8 {
        wait(here, || TYRNE_PROOF[2].load(Acquire) == 1);
    }
    if case() == 9 {
        wait(here, || TYRNE_HANDOFF.load(Acquire) == RELEASED);
        witness(1, 1);
    }
    fail()
}
