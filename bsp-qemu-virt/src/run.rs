//! Common post-admission controls and complete exception frames.
#[cfg(feature = "irq-check")]
#[path = "qualification.rs"]
mod mode;
#[cfg(feature = "irq-check")]
pub(crate) use mode::launch;
#[cfg(feature = "preempt")]
#[path = "preempt.rs"]
mod mode;
use crate::{
    cpu,
    primary::Local,
    run_gate::{Decision, Gate},
    startup, CPU, GIC,
};
use core::{
    arch::{asm, global_asm, naked_asm},
    cell::UnsafeCell,
    sync::atomic::{
        AtomicU32,
        Ordering::{Acquire, Relaxed, Release},
    },
};
#[cfg(feature = "preempt")]
pub(crate) use mode::{boot, RunRoot, MIXED};
use tyrne_hal::IrqController;

pub(crate) fn observed_stop() -> ! {
    // SAFETY: Under masks on an admitted CPU in high EL1, after acquiring
    // abort. The assembly tail ends all access without claiming the
    // original fault or using the stack. Rust has no equivalent branch.
    // Audit: UNSAFE-2026-0044 and UNSAFE-2026-0047.
    unsafe { asm!("b tyrne_run_stop", options(noreturn, nostack)) }
}

// SAFETY: Peers install this table before Ready, CPU 0 before release.
// The stackless fault tail works even during setup. Returning entries
// require Execute and the private stack. Only assembly can save before
// any prologue and restore after the last borrow.
// Audit: UNSAFE-2026-0042 and UNSAFE-2026-0044.
global_asm!(include_str!("run_vectors.s"), preempt=const cfg!(feature="preempt") as usize,
    remote=const cfg!(feature="remote-ipc") as usize, memory=const cfg!(feature="memory-check") as usize);

// SAFETY: Only the addresses of these linked symbols are used. The
// aligned vector table and stackless loop are in run_vectors.s. The
// linker places the high L0 in reserved RAM. No Rust implementation
// can provide their addresses. Audit: UNSAFE-2026-0041 and UNSAFE-2026-0042.
unsafe extern "C" {
    static tyrne_run_vectors: u8;
    #[cfg(feature = "irq-check")]
    static tyrne_irq_spin: u8;
    static __boot_pt_l0_hh: u8;
}

const STACK_BYTES: usize = 16384;
const GUARD: u64 = 0x37b4_f067_d914_812c;

const EL0T: u64 = 0x340;
const EL1H: u64 = 0x345;

#[repr(C, align(16))]
struct Stack(UnsafeCell<[u64; STACK_BYTES / 8]>);

// SAFETY: Only the released local CPU may initialize or use its stack.
// A static shared slice cannot provide exclusive raw stack storage.
// No other code accesses the bytes. Audit: UNSAFE-2026-0041.
unsafe impl Sync for Stack {}

// SAFETY: Assembly indexes this unique aligned stack array by admitted
// CPU before any Rust call can set SP. Audit: UNSAFE-2026-0041.
#[unsafe(no_mangle)]
static TYRNE_IRQ_STACKS: [Stack; 4] = [const { Stack(UnsafeCell::new([0; STACK_BYTES / 8])) }; 4];
static SETUP: Gate = Gate::new();
// SAFETY: The unique TYRNE_FAILED export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0041.
#[unsafe(no_mangle)]
static TYRNE_FAILED: AtomicU32 = AtomicU32::new(0);
// Per-affinity diagnostic only. Zero means no local fault. No register,
// address, capability or message content is exported.
// SAFETY: The unique TYRNE_CAUSE export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0041.
#[unsafe(no_mangle)]
static TYRNE_CAUSE: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
// SAFETY: The unique TYRNE_SETUP export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0041.
#[unsafe(no_mangle)]
pub(crate) static TYRNE_SETUP: AtomicU32 = AtomicU32::new(0);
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

    fn sentinels(id: usize, tag: u64, pc: usize, sp: u64, user: bool) -> Self {
        Self {
            x: core::array::from_fn(|i| (tag << 40) | i as u64),
            sp,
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

/// Wake peers waiting for setup without authorizing setup or execution.
pub(crate) fn abort_startup() {
    TYRNE_FAILED.store(1, Release);
    wake_peers();
}

fn wake_peers() {
    // SAFETY: Complete the release publication before signaling peers.
    // A compiler fence cannot order SEV. Audit: UNSAFE-2026-0041.
    unsafe { asm!("dsb sy", "sev", options(nostack)) };
}

// SAFETY: A guard failure may invalidate SP. Only a naked branch reaches
// the high EL1 failure tail without a stack access. Audit: UNSAFE-2026-0042.
#[unsafe(naked)]
pub(crate) extern "C" fn fail() -> ! {
    // SAFETY: EL1 in the high regime. A suspect guard must never cause
    // another stack-consuming call. Only assembly guarantees a direct
    // branch to the masked failure tail. Audit: UNSAFE-2026-0042.
    naked_asm!("mov w4, #1", "b tyrne_run_failure")
}

// SAFETY: The post-release panic path cannot push a new frame onto a
// suspect stack. Use a naked EL1 tail transfer. Audit: UNSAFE-2026-0042.
#[unsafe(naked)]
pub(crate) extern "C" fn panic_stop() -> ! {
    // SAFETY: High EL1 after release. No access to a possibly damaged
    // stack or failed lock before terminal publication. Rust cannot
    // guarantee this tail transfer. Audit: UNSAFE-2026-0042.
    naked_asm!("mov w4, #3", "b tyrne_run_failure")
}

pub(crate) fn require(ok: bool) {
    if !ok {
        fail()
    }
}

/// # Safety
///
/// A unique, validated peer calls this once with its Entering slot, a
/// valid private SP, high mapping and DAIF masked. It never returns.
// SAFETY: The admitted stub owns the aligned Entering slot until the
// release store. Only a naked entry can wait without touching the old
// stack after publication. Audit: UNSAFE-2026-0041.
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
        "adrp x3, TYRNE_FAILED", "add x3,x3,:lo12:TYRNE_FAILED",
        "2: ldar w2,[x3]", "cbnz w2,tyrne_run_stop",
        "ldar w2,[x1]", "cbnz w2,3f", "wfe", "b 2b",
        "3: b {setup}", setup=sym setup,
    )
}

fn release(count: u32) -> ! {
    // SAFETY: The primary is still masked in the high regime.
    // Install stackless failure handling before releasing any peer.
    // There is no safe register write. Audit: UNSAFE-2026-0041.
    unsafe {
        asm!("msr vbar_el1,{}", "isb", in(reg) core::ptr::addr_of!(tyrne_run_vectors),options(nostack));
    }
    if TYRNE_FAILED.load(Acquire) != 0 {
        observed_stop();
    }
    TYRNE_SETUP.store(count, Release);
    wake_peers();
    // SAFETY: The primary has installed run vectors and authorized
    // masked setup. Only setup writes its private initial frame.
    // Audit: UNSAFE-2026-0041.
    unsafe { setup() }
}

pub(crate) fn count() -> u64 {
    let now;
    // SAFETY: Only the executing EL1 reads its virtual counter. An ISB
    // orders the sample. No portable clock exists. Audit: UNSAFE-2026-0015.
    unsafe { asm!("isb","mrs {},cntvct_el0",out(reg) now,options(nostack)) };
    now
}

pub(crate) fn budget(hz: u64) -> impl FnMut() -> bool {
    let mut budget =
        crate::start_protocol::WaitBudget::new(count(), hz, crate::start_protocol::STALL_POLLS);
    // The run protocol also bounds total work even if the counter
    // advances very slowly. Whichever of the three limits comes first wins.
    let mut polls = 0..20_000_000;
    move || polls.next().is_some() && budget.within(count())
}

fn protect(id: usize) {
    let (mut ctl, tag, vectors): (u64, u64, usize);
    // SAFETY: Masked EL1, separate bank per admitted affinity, high
    // executable aligned VBAR. Clear only UMA in SCTLR. No safe
    // register API exists. Audit: UNSAFE-2026-0041.
    unsafe {
        asm!("msr vbar_el1,{vbar}", "msr tpidr_el1,{id}",
            "mrs {ctl},sctlr_el1","bic {ctl},{ctl},#0x200","msr sctlr_el1,{ctl}","isb",
            "mrs {ctl},sctlr_el1","mrs {tag},tpidr_el1","mrs {read},vbar_el1",
            vbar=in(reg) core::ptr::addr_of!(tyrne_run_vectors), id=in(reg) bank(id),
            ctl=out(reg) ctl, tag=out(reg) tag, read=out(reg) vectors,options(nostack));
    }
    require(
        ctl & 0x200 == 0
            && cpu::restrict_counters()
            && tag == bank(id)
            && vectors == core::ptr::addr_of!(tyrne_run_vectors) as usize
            && vectors % 2048 == 0,
    );
}

/// # Safety
///
/// Consume the freshly initialized exception slot of this CPU exactly
/// once. No references or work on the bootstrap stack may remain live.
// SAFETY: The unique setup caller supplies the initialized private frame
// in x0. A Rust prologue would use the outgoing SP before the switch.
// The linked entry is unique to this run image. Audit: UNSAFE-2026-0042.
#[unsafe(naked)]
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_run_enter(frame: *mut Frame) -> ! {
    // SAFETY: The unique slot immediately below the private top has
    // complete frame geometry. Changing SP requires a prologue-free
    // tail and cannot be expressed in safe Rust. Audit: UNSAFE-2026-0042.
    naked_asm!("mov sp,x0", "bl {ready}", "b tyrne_run_restore", ready=sym tyrne_run_ready)
}

/// # Safety
///
/// This admitted CPU must have a valid private bootstrap stack, run
/// vectors installed and DAIF masked. Setup must have been released.
/// Enter once on each CPU before any application work.
/// Audit: UNSAFE-2026-0041.
// SAFETY: Only the primary release path or its admitted peer tail enters
// once with masked private hardware state. A safe function cannot enforce
// that hardware handoff or consume the boot stack. Audit: UNSAFE-2026-0041.
unsafe extern "C" fn setup() -> ! {
    let here = Local::admitted();
    let id = here.id();
    protect(id);
    let hz = CPU.get(&here).frequency_hz();
    require((200..=u64::from(u32::MAX)).contains(&hz));
    // Exercise the same service path with a real empty interface.
    // Special IDs never reach source handling or EOIR.
    require(matches!(service(&here), Delivery::Empty));
    GIC.get(&here).enable(cpu::TIMER_IRQ);

    // SAFETY: one-shot setup under all masks. The first two guard
    // words and top frame are disjoint, aligned and private. No safe
    // reference may outlive the handoff. Audit: UNSAFE-2026-0041.
    unsafe {
        stack(&here)
            .cast::<[u64; 2]>()
            .write_volatile([GUARD, !GUARD]);
        slot(&here).write(Frame::EMPTY);
    }
    // SAFETY: The complete initial frame is above the new stack.
    // No lock or arena borrow crosses this handoff. The masked
    // continuation publishes readiness on that stack. Audit: UNSAFE-2026-0042.
    unsafe { tyrne_run_enter(slot(&here)) }
}

/// # Safety
///
/// The naked entry calls once at EL1 with DAIF masked, using the admitted
/// CPU's run stack. Its initialized exception slot must be above SP.
/// Audit: UNSAFE-2026-0042.
// SAFETY: Only the linked entry calls this symbol after installing the
// owner's SP beneath its complete frame. A safe caller cannot guarantee
// this precise stack position or one-shot entry. Audit: UNSAFE-2026-0042.
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_run_ready() {
    let here = Local::admitted();
    let id = here.id();
    let hz = CPU.get(&here).frequency_hz();
    guard(&here);
    SETUP.publish(id);
    if id == 0
        && SETUP.decide(
            TYRNE_SETUP.load(Acquire) as usize,
            &TYRNE_FAILED,
            budget(hz),
            || {},
        ) == Decision::Expired
    {
        fail();
    }
    match SETUP.acquire(&TYRNE_FAILED, budget(hz)) {
        Decision::Expired => fail(),
        Decision::Observed => {
            #[cfg(feature = "preempt")]
            mode::check_stop();
            observed_stop()
        }
        Decision::Execute => {}
    }
    #[cfg(feature = "memory-check")]
    {
        crate::mmu::shared::execute(&here);
        guard(&here);
        mode::check_stop();
    }
    let initial = mode::initial(&here);
    // SAFETY: The naked entry reserved the complete slot above this
    // masked continuation. No live reference crosses its replacement.
    // Raw stack writing is intrinsic to ERET. Audit: UNSAFE-2026-0042.
    unsafe { slot(&here).write(initial) };
    guard(&here);
    arm(hz);
    #[cfg(feature = "preempt")]
    mode::check_stop();
    #[cfg(feature = "irq-check")]
    if TYRNE_FAILED.load(Acquire) != 0 {
        observed_stop();
    }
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

enum Delivery {
    Empty,
    #[cfg(feature = "remote-ipc")]
    Signal,
    Tick,
}

fn service(here: &Local) -> Delivery {
    let gic = GIC.get(here);
    let Some(ack) = gic.acknowledge() else {
        return Delivery::Empty;
    };
    let line = ack.line();
    #[cfg(feature = "remote-ipc")]
    if line.0 < 16 {
        let source = gic.finish(ack);
        mode::signal(here, line.0, source);
        return Delivery::Signal;
    }
    let ctl: u64;
    // SAFETY: No nesting. Stop the local level source before EOIR.
    // No safe timer register read exists. Audit: UNSAFE-2026-0021.
    unsafe {
        asm!("mrs {},cntv_ctl_el0","msr cntv_ctl_el0,{}","isb",
        out(reg) ctl,in(reg) 2u64,options(nostack));
    };
    gic.end_of_interrupt(ack);
    require(line == cpu::TIMER_IRQ && ctl & 7 == 5);
    Delivery::Tick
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

fn check_high() {
    let high: usize;
    // SAFETY: Read-only EL1 observation against the linked kernel root.
    // No portable equivalent. Audit: UNSAFE-2026-0042.
    unsafe { asm!("mrs {},ttbr1_el1",out(reg) high,options(nostack)) };
    require(high == core::ptr::addr_of!(__boot_pt_l0_hh) as usize & 0xffff_ffff);
}

/// # Safety
///
/// Only the complete run IRQ trampoline calls this with an initialized
/// aligned frame, no nested IRQs and exclusive `SP_EL1` storage.
// SAFETY: The sole IRQ trampoline saves the complete local frame before
// entering this symbol with DAIF masked. A safe function cannot express
// exception-stack provenance or exclude nested entry.
// Audit: UNSAFE-2026-0042.
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_timer_entry(raw: *mut Frame) {
    let here = Local::admitted();
    require(raw == slot(&here));
    #[cfg(feature = "remote-ipc")]
    let before = mode::delivered(&here);
    let timer = matches!(service(&here), Delivery::Tick);
    #[cfg(feature = "preempt")]
    if TYRNE_FAILED.load(Acquire) != 0 {
        mode::check_stop();
    }
    #[cfg(feature = "irq-check")]
    if TYRNE_FAILED.load(Acquire) != 0 {
        observed_stop();
    }
    guard(&here);
    // SAFETY: Assembly wrote all 832 bytes on the exclusive stack.
    // End this borrow before the restore tail. A safe frontend cannot
    // construct a hardware exception frame. Audit: UNSAFE-2026-0042.
    let frame = unsafe { &mut *raw };
    check_high();
    #[cfg(feature = "remote-ipc")]
    mode::record_delivery(&here, before, frame.status);
    mode::interrupt(&here, frame, timer);
}
