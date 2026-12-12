//! Complete post-admission exception frames and isolated timer qualification.
//! The only cross-CPU writes are admission, terminal reports and failure.
use crate::{cpu, primary::Local, run_gate::Gate, startup, CPU, GIC};
use core::{
    arch::{asm, global_asm, naked_asm},
    cell::UnsafeCell,
    sync::atomic::{
        AtomicU32, AtomicU64, AtomicUsize,
        Ordering::{Acquire, Relaxed, Release},
    },
};
use tyrne_hal::{Console, IrqController, MappingFlags, Mmu, VirtAddr, PAGE_SIZE};
use tyrne_kernel::mm::AddressSpaceHandle;

// SAFETY: ADR-0052. Full save precedes every Rust entry. Only the
// post-admission setup installs this table with valid private SP_EL1.
// The compiler cannot supply asynchronous entry. Audit: UNSAFE-2026-0042.
global_asm!(include_str!("run_vectors.s"));

// SAFETY: Only the addresses of these linked symbols are used. The
// aligned vector table and stackless loop are in run_vectors.s. The
// linker places the high L0 in reserved RAM. No Rust implementation
// can provide their addresses. Audit: UNSAFE-2026-0041 and UNSAFE-2026-0042.
unsafe extern "C" {
    static tyrne_run_vectors: u8;
    static tyrne_irq_spin: u8;
    static __boot_pt_l0_hh: u8;
}

const STACK_BYTES: usize = 16384;
const GUARD: u64 = 0x37b4_f067_d914_812c;
const SAMPLES: u32 = 4;
const EL0T: u64 = 0x340;
const EL1H: u64 = 0x345;

#[repr(C, align(16))]
struct Stack(UnsafeCell<[u64; STACK_BYTES / 8]>);

// SAFETY: Only the released local CPU may initialize or use its stack.
// A static shared slice cannot provide exclusive raw stack storage.
// No other code accesses the bytes. Audit: UNSAFE-2026-0041.
unsafe impl Sync for Stack {}

#[unsafe(no_mangle)]
static TYRNE_IRQ_STACKS: [Stack; 4] = [const { Stack(UnsafeCell::new([0; STACK_BYTES / 8])) }; 4];
static SETUP: Gate = Gate::new();
#[unsafe(no_mangle)]
static TYRNE_FAILED: AtomicU32 = AtomicU32::new(0);
#[unsafe(no_mangle)]
static TYRNE_SETUP: AtomicU32 = AtomicU32::new(0);
static USER_ENTRY: AtomicUsize = AtomicUsize::new(0);
static USER_SP: AtomicUsize = AtomicUsize::new(0);
static ROOT: AtomicUsize = AtomicUsize::new(0);
static DONE: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static TICKS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static PROGRESS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Every byte initialized before the first Rust borrow. The final
/// pair holds a privileged observation and an explicit zero word.
#[derive(Clone, Copy, Eq, PartialEq)]
#[repr(C, align(16))]
struct Frame {
    x: [u64; 31],
    sp: u64,
    pc: u64,
    status: u64,
    q: [[u64; 2]; 32],
    fpcr: u64,
    fpsr: u64,
    thread: u64,
    readonly: u64,
    bank: u64,
    zero: u64,
}

const _: () = {
    assert!(core::mem::size_of::<Frame>() == 832);
    assert!(core::mem::align_of::<Frame>() == 16);
    assert!(core::mem::offset_of!(Frame, x) == 0);
    assert!(core::mem::offset_of!(Frame, sp) == 248);
    assert!(core::mem::offset_of!(Frame, pc) == 256);
    assert!(core::mem::offset_of!(Frame, status) == 264);
    assert!(core::mem::offset_of!(Frame, q) == 272);
    assert!(core::mem::offset_of!(Frame, fpcr) == 784);
    assert!(core::mem::offset_of!(Frame, fpsr) == 792);
    assert!(core::mem::offset_of!(Frame, thread) == 800);
    assert!(core::mem::offset_of!(Frame, readonly) == 808);
    assert!(core::mem::offset_of!(Frame, bank) == 816);
    assert!(core::mem::offset_of!(Frame, zero) == 824);
    assert!(core::mem::size_of::<AtomicU32>() == 4);
    assert!(core::mem::align_of::<AtomicU32>() == 4);
    assert!(crate::start_protocol::READY == 3);
};

impl Frame {
    const EMPTY: Self = Self {
        x: [0; 31],
        sp: 0,
        pc: 0,
        status: 0,
        q: [[0; 2]; 32],
        fpcr: 0,
        fpsr: 0,
        thread: 0,
        readonly: 0,
        bank: 0,
        zero: 0,
    };

    fn pattern(id: usize, user: bool) -> Self {
        let tag = 0x1000 | ((id as u64) << 8) | (u64::from(user) << 11);
        let pc = if user {
            USER_ENTRY.load(Relaxed)
        } else {
            core::ptr::addr_of!(tyrne_irq_spin) as usize
        };
        Self {
            x: core::array::from_fn(|i| (tag << 40) | i as u64),
            sp: if user {
                USER_SP.load(Relaxed) as u64
            } else {
                tag << 4
            },
            pc: pc as u64,
            status: 0xa000_0000 | if user { EL0T } else { EL1H },
            q: core::array::from_fn(|i| [tag << 32 | i as u64, !(tag << 32 | i as u64)]),
            fpcr: if user { 1 << 22 } else { 2 << 22 },
            fpsr: if user { 0x10 } else { 1 },
            thread: tag | 0x55,
            readonly: tag | 0xaa,
            bank: bank(id),
            zero: 0,
        }
    }
}

const fn bank(id: usize) -> u64 {
    0x7000 | id as u64
}

fn stack(here: &Local) -> *mut u64 {
    TYRNE_IRQ_STACKS[here.id()].0.get().cast()
}

fn slot(here: &Local) -> *mut Frame {
    stack(here)
        .wrapping_byte_add(STACK_BYTES - core::mem::size_of::<Frame>())
        .cast()
}

pub(crate) fn started() -> bool {
    TYRNE_SETUP.load(Acquire) != 0
}

#[unsafe(naked)]
pub(crate) extern "C" fn fail() -> ! {
    // SAFETY: EL1 in the high regime. A suspect guard must never cause
    // another stack-consuming call. Only assembly guarantees a direct
    // branch to the masked failure tail. Audit: UNSAFE-2026-0042.
    naked_asm!("b tyrne_run_fault")
}

fn require(ok: bool) {
    if !ok {
        fail()
    }
}

/// # Safety
///
/// A unique, validated peer calls this once with its Entering slot, a
/// valid private SP, high mapping and DAIF masked. It never returns.
#[unsafe(naked)]
pub(crate) unsafe extern "C" fn publish(slot: *mut u32) -> ! {
    // SAFETY: The slot remains live and exclusive. Release Ready without
    // using the stack until CPU 0 permits masked setup. An ordinary Rust
    // call could access the old stack while waiting. Audit: UNSAFE-2026-0041.
    naked_asm!(
        // Cover the entire post-Ready interval with the stackless fault path.
        "adrp x1, tyrne_run_vectors", "add x1,x1,:lo12:tyrne_run_vectors",
        "msr vbar_el1,x1", "isb",
        "mov w1, #3", "stlr w1, [x0]",
        "adrp x1, TYRNE_SETUP", "add x1,x1,:lo12:TYRNE_SETUP",
        "2: ldar w2,[x1]", "cbnz w2,3f", "wfe", "b 2b",
        "3: b {setup}", setup=sym setup,
    )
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
    // SAFETY: The primary is still masked in the high regime.
    // Install stackless failure handling before releasing any peer.
    // There is no safe register write. Audit: UNSAFE-2026-0041.
    unsafe {
        asm!("msr vbar_el1,{}", "isb", in(reg) core::ptr::addr_of!(tyrne_run_vectors),options(nostack));
    }
    USER_ENTRY.store(entry.0, Relaxed);
    USER_SP.store(top.0, Relaxed);
    ROOT.store(root, Relaxed);
    TYRNE_SETUP.store(count, Release);
    // SAFETY: Complete the setup store before waking coherent peers.
    // A compiler fence cannot order SEV. Audit: UNSAFE-2026-0041.
    unsafe { asm!("dsb sy", "sev", options(nostack)) };
    setup()
}

fn count() -> u64 {
    let now;
    // SAFETY: Only the executing EL1 reads its virtual counter. An ISB
    // orders the sample. No portable clock exists. Audit: UNSAFE-2026-0015.
    unsafe { asm!("isb","mrs {},cntvct_el0",out(reg) now,options(nostack)) };
    now
}

fn budget(hz: u64) -> impl FnMut() -> bool {
    let start = count();
    let mut polls = 0..20_000_000;
    move || polls.next().is_some() && count().wrapping_sub(start) < hz
}

fn protect(id: usize) {
    let (mut ctl, timer, features, mut pmu, tag, vectors): (u64, u64, u64, u64, u64, usize);
    // SAFETY: Masked EL1, separate bank per admitted affinity, high
    // executable aligned VBAR. Clear only UMA in SCTLR. All timers and
    // counters remain privileged. No safe register API exists.
    // Audit: UNSAFE-2026-0041.
    unsafe {
        asm!("msr vbar_el1,{vbar}", "msr tpidr_el1,{id}", "msr cntkctl_el1,xzr",
            "mrs {ctl},sctlr_el1","bic {ctl},{ctl},#0x200","msr sctlr_el1,{ctl}","isb",
            "mrs {ctl},sctlr_el1","mrs {timer},cntkctl_el1","mrs {feat},id_aa64dfr0_el1",
            "mrs {tag},tpidr_el1","mrs {read},vbar_el1",
            vbar=in(reg) core::ptr::addr_of!(tyrne_run_vectors), id=in(reg) bank(id),
            ctl=out(reg) ctl, timer=out(reg) timer,feat=out(reg) features,
            tag=out(reg) tag, read=out(reg) vectors,options(nostack));
    }
    require(
        ctl & 0x200 == 0
            && timer == 0
            && tag == bank(id)
            && vectors == core::ptr::addr_of!(tyrne_run_vectors) as usize
            && vectors % 2048 == 0,
    );
    match (features >> 8) & 15 {
        0 => {}
        1 => {
            // SAFETY: PMUv3 detected before register access. Only EL1
            // can deny EL0 PMU access and verify it. Audit: UNSAFE-2026-0041.
            unsafe {
                asm!("msr pmuserenr_el0,xzr","isb","mrs {},pmuserenr_el0",
                out(reg) pmu,options(nostack));
            };
            require(pmu == 0);
        }
        _ => fail(),
    }
}

/// # Safety
///
/// Consume the freshly initialized exception slot of this CPU exactly
/// once. No references or work on the bootstrap stack may remain live.
#[unsafe(naked)]
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_run_enter(frame: *mut Frame) -> ! {
    // SAFETY: The unique slot immediately below the private top has
    // complete frame geometry. Changing SP requires a prologue-free
    // tail and cannot be expressed in safe Rust. Audit: UNSAFE-2026-0042.
    naked_asm!("mov sp,x0", "bl {ready}", "b tyrne_run_restore", ready=sym tyrne_run_ready)
}

extern "C" fn setup() -> ! {
    let here = Local::admitted();
    let id = here.id();
    protect(id);
    let hz = CPU.get(&here).frequency_hz();
    require((200..=u64::from(u32::MAX)).contains(&hz));
    // Exercise the same service path with a real empty interface.
    // Special IDs never reach source handling or EOIR.
    require(!service(&here));
    GIC.get(&here).enable(cpu::TIMER_IRQ);
    // SAFETY: one-shot setup under all masks. The first two guard
    // words and top frame are disjoint, aligned and private. No safe
    // reference may outlive the handoff. Audit: UNSAFE-2026-0041.
    unsafe {
        stack(&here)
            .cast::<[u64; 2]>()
            .write_volatile([GUARD, !GUARD]);
        slot(&here).write(Frame::pattern(id, false));
    }
    // SAFETY: The complete initial frame is above the new stack.
    // No lock or arena borrow crosses this handoff. The masked
    // continuation publishes readiness on that stack. Audit: UNSAFE-2026-0042.
    unsafe { tyrne_run_enter(slot(&here)) }
}

#[unsafe(no_mangle)]
extern "C" fn tyrne_run_ready() {
    let here = Local::admitted();
    let id = here.id();
    let hz = CPU.get(&here).frequency_hz();
    guard(&here);
    SETUP.publish(id);
    if id == 0 {
        SETUP.decide(
            TYRNE_SETUP.load(Acquire) as usize,
            &TYRNE_FAILED,
            budget(hz),
            || {},
        );
    }
    require(SETUP.acquire(&TYRNE_FAILED, budget(hz)));
    arm(hz);
    require(TYRNE_FAILED.load(Acquire) == 0);
}

fn arm(hz: u64) {
    let next = count().wrapping_add(hz.div_ceil(200));
    // SAFETY: Local validated frequency. A fresh compare precedes
    // unmasking the source. No safe timer register write exists.
    // Audit: UNSAFE-2026-0021.
    unsafe {
        asm!("msr cntv_cval_el0,{}", "isb","msr cntv_ctl_el0,{}", "isb",
        in(reg) next,in(reg) 1u64,options(nostack));
    };
}

fn service(here: &Local) -> bool {
    let gic = GIC.get(here);
    let Some(ack) = gic.acknowledge() else {
        return false;
    };
    let line = ack.line();
    let (ctl, mask): (u64, u64);
    // SAFETY: No nesting. Stop the local level source before EOIR.
    // No safe timer or DAIF read exists. Audit: UNSAFE-2026-0021.
    unsafe {
        asm!("mrs {},cntv_ctl_el0","mrs {},daif","msr cntv_ctl_el0,{}","isb",
        out(reg) ctl,out(reg) mask,in(reg) 2u64,options(nostack));
    };
    gic.end_of_interrupt(ack);
    require(line == cpu::TIMER_IRQ && ctl & 7 == 5 && mask & 0x3c0 == 0x3c0);
    true
}

fn guard(here: &Local) {
    // SAFETY: The volatile guard is initialized before entry and never
    // aliases the exception frame. It lies below the statically bounded
    // stack. An ordinary read could be elided. Audit: UNSAFE-2026-0041.
    let observed = unsafe { stack(here).cast::<[u64; 2]>().read_volatile() };
    if observed != [GUARD, !GUARD] {
        fail()
    }
}

/// # Safety
///
/// Only the complete run IRQ trampoline calls this with an initialized
/// aligned frame, no nested IRQs and exclusive `SP_EL1` storage.
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_timer_entry(raw: *mut Frame) {
    let here = Local::admitted();
    let id = here.id();
    require(raw == slot(&here));
    if !service(&here) {
        return;
    }
    require(TYRNE_FAILED.load(Acquire) == 0);
    guard(&here);
    // SAFETY: Assembly wrote all 832 bytes on the exclusive stack.
    // End this borrow before the restore tail. A safe frontend cannot
    // construct a hardware exception frame. Audit: UNSAFE-2026-0042.
    let frame = unsafe { &mut *raw };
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
    if tick.wrapping_add(1).is_multiple_of(SAMPLES) {
        require(frame.x[0] > expected.x[0]);
    }
    expected.pc = frame.pc;
    expected.x[0] = frame.x[0];
    require(*frame == expected);
    let high: usize;
    // SAFETY: Read-only EL1 observation against the linked kernel root.
    // No portable equivalent. Audit: UNSAFE-2026-0042.
    unsafe { asm!("mrs {},ttbr1_el1",out(reg) high,options(nostack)) };
    require(high == core::ptr::addr_of!(__boot_pt_l0_hh) as usize & 0xffff_ffff);
    if id == 0 {
        require(crate::mmu::installed(ROOT.load(Acquire)));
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
    arm(CPU.get(&here).frequency_hz());
}

/// # Safety
///
/// A masked peer supplies only its own aligned, live report word and
/// completed count. It must never access application state again.
#[unsafe(naked)]
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_irq_report(slot: *mut u32, ticks: u32) -> ! {
    // SAFETY: AAPCS64 passes the slot in X0 and count in W1. No
    // epilogue or new Rust frame may follow the terminal publication.
    // Only a naked tail guarantees this. Audit: UNSAFE-2026-0042.
    naked_asm!("stlr w1, [x0]", "b tyrne_rejected")
}

#[unsafe(no_mangle)]
extern "C" fn tyrne_irq_finish() -> ! {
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
        require(within() && TYRNE_FAILED.load(Acquire) == 0);
        core::hint::spin_loop();
    }
    require(within() && TYRNE_FAILED.load(Acquire) == 0);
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
