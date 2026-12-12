//! Isolated timer and register control without scheduling.
use super::{
    arm, budget, fail, guard, naked_asm, release, require, startup, tyrne_irq_spin, Acquire,
    AtomicU32, Frame, Local, Relaxed, CPU, TYRNE_FAILED, TYRNE_SETUP,
};
use core::sync::atomic::{AtomicU64, AtomicUsize};
use tyrne_hal::{Console, MappingFlags, Mmu, VirtAddr, PAGE_SIZE};
use tyrne_kernel::mm::AddressSpaceHandle;

const SAMPLES: u32 = 4;
static USER_ENTRY: AtomicUsize = AtomicUsize::new(0);
static USER_SP: AtomicUsize = AtomicUsize::new(0);
static ROOT: AtomicUsize = AtomicUsize::new(0);
static DONE: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static TICKS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static PROGRESS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

impl Frame {
    fn pattern(id: usize, user: bool) -> Self {
        let tag = 0x1000 | ((id as u64) << 8) | (u64::from(user) << 11);
        let pc = if user {
            USER_ENTRY.load(Relaxed)
        } else {
            core::ptr::addr_of!(tyrne_irq_spin) as usize
        };
        let sp = if user {
            USER_SP.load(Relaxed) as u64
        } else {
            tag << 4
        };
        Self::sentinels(id, tag, pc, sp, user)
    }
}

/// Called once from the completed C1 boot, before cooperative entry.
pub(crate) fn launch(count: u32, handle: AddressSpaceHandle, entry: VirtAddr, top: VirtAddr) {
    let here = crate::primary::require_primary();
    let root = {
        let arena = crate::AS_ARENA.borrow(&here);
        let space = tyrne_kernel::mm::get_address_space(&arena, handle).unwrap_or_else(|| fail());
        let mmu = crate::MMU.get(&here);
        let stack_page = VirtAddr(top.0.checked_sub(PAGE_SIZE).unwrap_or_else(|| fail()));
        let (code, rx) = mmu
            .translate(space.inner(), entry)
            .unwrap_or_else(|_| fail());
        let (stack, rw) = mmu
            .translate(space.inner(), stack_page)
            .unwrap_or_else(|_| fail());
        require(
            entry.0 == crate::USERSPACE_IMAGE_BASE_VA
                && top.0.is_multiple_of(PAGE_SIZE)
                && code != stack
                && rx == MappingFlags::USER | MappingFlags::EXECUTE
                && rw == MappingFlags::USER | MappingFlags::WRITE,
        );
        mmu.activate(space.inner());
        space.inner().root().as_usize()
    };
    require(crate::mmu::installed(root) && startup::online().count_ones() == count);
    USER_ENTRY.store(entry.0, Relaxed);
    USER_SP.store(top.0, Relaxed);
    ROOT.store(root, Relaxed);
    release(count)
}

pub(super) fn initial(here: &Local) -> Frame {
    Frame::pattern(here.id(), false)
}

pub(super) fn interrupt(here: &Local, frame: &mut Frame, timer: bool) {
    let id = here.id();
    let tick = TICKS[id].load(Relaxed);
    let user = tick >= SAMPLES;
    let mut expected = Frame::pattern(id, user);
    let prior = PROGRESS[id].load(Relaxed);
    require(
        frame.x[0] >> 40 == expected.x[0] >> 40
            && frame.x[0] >= prior
            && (frame.pc == expected.pc || frame.pc == expected.pc.wrapping_add(4)),
    );
    // TCG may deschedule a vCPU between rearm and ERET. A fresh
    // expiration can then precede the next instruction. Require actual
    // progress in each privilege interval, with no regression.
    if timer && tick.wrapping_add(1).is_multiple_of(SAMPLES) {
        require(frame.x[0] > expected.x[0]);
    }
    expected.pc = frame.pc;
    expected.x[0] = frame.x[0];
    require(*frame == expected);
    if id == 0 {
        require(crate::mmu::installed(ROOT.load(Acquire)));
    }
    if !timer {
        return;
    }
    let tick = tick.wrapping_add(1);
    TICKS[id].store(tick, Relaxed);
    PROGRESS[id].store(frame.x[0], Relaxed);
    if tick == SAMPLES && id == 0 {
        // The same qualification program now executes at EL0. No
        // scheduling or user-supplied return state is involved.
        *frame = Frame::pattern(0, true);
        PROGRESS[id].store(0, Relaxed);
    } else if tick.is_multiple_of(SAMPLES) {
        // Return to a clean, masked EL1 terminal continuation. Only
        // fixed kernel values reach the privilege-changing ERET.
        *frame = Frame {
            status: 0x3c5,
            pc: tyrne_irq_finish as *const () as u64,
            ..Frame::EMPTY
        };
        return;
    }
    arm(CPU.get(here).frequency_hz());
}

/// # Safety
///
/// A masked peer supplies only its own aligned, live report word and
/// completed count. It must never access application state again.
// SAFETY: The retiring peer owns the aligned report word. Only the
// unique naked tail avoids stack or shared access after its release
// store. Audit: UNSAFE-2026-0042.
#[unsafe(naked)]
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_irq_report(slot: *mut u32, ticks: u32) -> ! {
    // SAFETY: AAPCS64 passes the slot in X0 and count in W1. No
    // epilogue or new Rust frame may follow the terminal publication.
    // Only a naked tail guarantees this. Audit: UNSAFE-2026-0042.
    naked_asm!("stlr w1, [x0]", "b tyrne_rejected")
}

/// # Safety
///
/// Enter only via the terminal ERET with the admitted CPU's run stack and
/// all masks set, after it has completed its final qualification sample.
/// Audit: UNSAFE-2026-0042.
// SAFETY: Only the terminal frame selects this symbol on a masked private
// stack after the final sample. A safe call cannot verify the ERET state
// or rule out further IRQ work. Audit: UNSAFE-2026-0042.
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_irq_finish() -> ! {
    let here = Local::admitted();
    guard(&here);
    let id = here.id();
    let ticks = TICKS[id].load(Relaxed);
    if id != 0 {
        // SAFETY: Exclusive terminal report for this admitted peer.
        // No shared access may follow the store. Audit: UNSAFE-2026-0042.
        unsafe { tyrne_irq_report(DONE[id].as_ptr(), ticks) }
    }
    let primary = crate::primary::require_primary();
    let console = crate::CONSOLE.get(&primary);
    let n = TYRNE_SETUP.load(Acquire) as usize;
    require(ticks == 2 * SAMPLES);
    let mut within = budget(CPU.get(&here).frequency_hz());
    while !DONE[1..n].iter().all(|v| v.load(Acquire) == SAMPLES) {
        if TYRNE_FAILED.load(Acquire) != 0 {
            super::observed_stop()
        }
        require(within());
        core::hint::spin_loop();
    }
    if TYRNE_FAILED.load(Acquire) != 0 {
        super::observed_stop()
    }
    require(within());
    for i in 0..TYRNE_SETUP.load(Acquire) {
        // All three values are single digits. Use a fixed diagnostic
        // after verification, without bringing formatting into this stack.
        const _: () = assert!(SAMPLES == 4);
        console.write_bytes(b"tyrne: irq cpu=");
        console.write_bytes(&[b'0'.wrapping_add(u8::try_from(i).unwrap_or_else(|_| fail()))]);
        console.write_bytes(b" el1=4 el0=");
        console.write_bytes(if i == 0 { b"4" } else { b"0" });
        console.write_bytes(b" source=27 registers=ok canary=ok\n");
    }
    console.write_bytes(b"tyrne: irq qualification complete\n");
    startup::reject()
}
