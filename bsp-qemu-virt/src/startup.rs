//! QEMU-specific power and execution checks (ADR-0050).
use crate::{
    cpu, gic,
    start_protocol::{self as protocol, Platform, Rendezvous, MAX},
};
use core::arch::{asm, global_asm};
use core::fmt::Write;
use core::sync::atomic::{AtomicU64, Ordering};
use tyrne_hal::mmu::vmsav8::{
    MAIR_EL1_VALUE, SCTLR_EL1_MMU_ENABLE_MASK, TCR_EL1_EPD0_BIT, TCR_EL1_VALUE_HIGH_HALF,
};
use tyrne_hal::{kernel_va_to_phys, FmtWriter, VirtAddr};

const _: () = assert!(TCR_EL1_VALUE_HIGH_HALF >> 48 == 0);
pub(crate) const PEER_STACK_BYTES: usize = 16 * 1024;
const _: () = assert!(PEER_STACK_BYTES.is_power_of_two());

// SAFETY: Linker assertions pin entry and page-aligned stacks. Only the
// fixed PSCI stub can claim a peer slot. It installs translations without
// stack access and uses the claimed stack only after acquiring its word.
// Rust cannot establish its own initial SP. Audit: UNSAFE-2026-0036.
global_asm!(include_str!("secondary.s"),
    stack_shift = const PEER_STACK_BYTES.trailing_zeros(),
    mair = const MAIR_EL1_VALUE, enable = const SCTLR_EL1_MMU_ENABLE_MASK,
    tcr_low = const TCR_EL1_VALUE_HIGH_HALF & 0xffff,
    tcr_mid = const (TCR_EL1_VALUE_HIGH_HALF >> 16) & 0xffff,
    tcr_high = const TCR_EL1_VALUE_HIGH_HALF >> 32,
    epd0 = const TCR_EL1_EPD0_BIT, requested = const protocol::REQUESTED,
    entering = const protocol::ENTERING, ready = const protocol::READY,
    invalid_token = const cfg!(feature="smp-bad-token") as usize,
);

// SAFETY: The unique TYRNE_BOOT export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0036.
#[unsafe(no_mangle)]
static TYRNE_BOOT: Rendezvous = Rendezvous::new();

// SAFETY: The linker and secondary.s define these symbols. Static u8
// declarations name addresses only and are never read. The two assembly
// tails have no return path. Rejection needs no input and Ready takes
// exactly one aligned slot pointer in x0 per AAPCS64. The PC witness is
// an AAPCS64 leaf returning its own address in x0. Rust cannot name the
// linker bounds or guarantee these instruction sequences.
// Audit: UNSAFE-2026-0036, UNSAFE-2026-0037.
unsafe extern "C" {
    static tyrne_secondary: u8;
    static tyrne_park_vectors: u8;
    fn tyrne_rejected() -> !;
    fn tyrne_record_pc() -> u64;
    static __boot_pt_l0_hh: u8;
    #[cfg(not(any(feature = "irq-check", feature = "preempt")))]
    fn tyrne_publish_ready(slot: *mut u32) -> !;
}

// One writer per row, then immutable. Relaxed accesses are sequenced
// before the assembly release and after the coordinator's acquire.
type Report = [u64; 11];
static REPORTS: [[AtomicU64; 11]; MAX] = [const { [const { AtomicU64::new(0) }; 11] }; MAX];

#[cfg(any(feature = "irq-check", feature = "preempt"))]
pub(crate) fn admitted() -> bool {
    // The panic path needs only the phase. Avoid all mask arithmetic.
    TYRNE_BOOT.admitted()
}

#[cfg(any(feature = "irq-check", feature = "preempt"))]
pub(crate) fn online() -> u32 {
    TYRNE_BOOT.masks().1
}

pub(crate) fn entering(id: usize) -> bool {
    TYRNE_BOOT.entering(id)
}

static BANKS: [AtomicU64; MAX] = [const { AtomicU64::new(0) }; MAX];

fn record(id: usize, target: u32, here: &crate::primary::Local) -> bool {
    let sched = crate::SCHED.borrow(here);
    if !sched.before_dispatch(id == 0 && !cfg!(feature = "preempt"))
        || crate::CPU.get(here).frequency_hz() == 0
    {
        return false;
    }
    let bank = core::ptr::from_ref(&*sched) as u64;
    BANKS[id].store(bank, Ordering::Relaxed);
    drop(sched);
    let (sp, el, mask, tcr, ttbr0, ttbr1, mair, sctlr): (u64, u64, u64, u64, u64, u64, u64, u64);
    // SAFETY: EL1 reads its own live registers after high migration.
    // The linked leaf returns its live PC in x0 without touching SP.
    // No safe Rust operation can witness this PC, SP or translation
    // settings. Audit: UNSAFE-2026-0037.
    let pc = unsafe {
        asm!("mov {sp}, sp", "mrs {el}, CurrentEL", "mrs {mask}, daif",
            "mrs {tcr}, tcr_el1", "mrs {low}, ttbr0_el1", "mrs {high}, ttbr1_el1",
            "mrs {mair}, mair_el1", "mrs {ctl}, sctlr_el1",
            sp=out(reg) sp, el=out(reg) el, mask=out(reg) mask,
            tcr=out(reg) tcr, low=out(reg) ttbr0, high=out(reg) ttbr1, mair=out(reg) mair,
            ctl=out(reg) sctlr, options(nostack));
        tyrne_record_pc()
    };
    let values = [
        cpu::affinity(),
        u64::from(target),
        pc,
        sp,
        el >> 2,
        mask,
        tcr,
        ttbr0,
        ttbr1,
        mair,
        sctlr,
    ];
    for (dst, value) in REPORTS[id].iter().zip(values) {
        dst.store(value, Ordering::Relaxed);
    }
    true
}

fn report(id: usize) -> Report {
    REPORTS[id]
        .each_ref()
        .map(|field| field.load(Ordering::Relaxed))
}

fn stack(id: usize) -> (usize, usize) {
    if id == 0 {
        return (
            core::ptr::addr_of!(crate::__stack_bottom) as usize,
            core::ptr::addr_of!(crate::__stack_top) as usize,
        );
    }
    let end = (core::ptr::addr_of!(crate::__secondary_stacks) as usize) + id * PEER_STACK_BYTES;
    (end - PEER_STACK_BYTES, end)
}

/// # Safety
///
/// Only the high stub may call this after claiming the matching word and
/// installing its private stack. The permanent GIC aliases must be live.
/// Audit: UNSAFE-2026-0036.
// SAFETY: Only the high secondary stub branches here after acquiring a
// private slot and installing its mapped stack. Rust cannot establish
// the initial stack or the linked entry ABI. Audit: UNSAFE-2026-0036.
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_peer_main(id: usize) -> ! {
    if !(1..MAX).contains(&id)
        || cpu::affinity() != id as u64
        || TYRNE_BOOT.slots[id].load(Ordering::Acquire) != protocol::ENTERING
    {
        reject_claim();
    }
    let here = crate::primary::Local::entering();
    // SAFETY: The Entering owner is at EL1 with full masks and has no
    // existing timer handle. Requires privileged counter access.
    // Audit: UNSAFE-2026-0006.
    crate::CPU.init(&here, unsafe { cpu::QemuVirtCpu::new() });
    crate::SCHED.init(
        &here,
        core::cell::RefCell::new(tyrne_kernel::sched::Scheduler::new()),
    );
    // SAFETY: The board kernel owns these high MMIO aliases. This peer
    // programs only its own bank, once, with DAIF masked. Safe references
    // cannot establish device ownership. Audit: UNSAFE-2026-0019.
    let target = unsafe {
        let local = gic::QemuVirtGic::new(
            tyrne_hal::phys_to_kernel_va(tyrne_hal::PhysAddr(gic::QEMU_VIRT_GIC_DISTRIBUTOR_BASE))
                .0,
            tyrne_hal::phys_to_kernel_va(tyrne_hal::PhysAddr(
                gic::QEMU_VIRT_GIC_CPU_INTERFACE_BASE,
            ))
            .0,
        );
        crate::GIC.init(&here, local);
        crate::GIC.get(&here).init_local()
    };
    if !target.is_some_and(|target| record(id, target, &here)) {
        reject_claim();
    }
    // SAFETY: Exclusive Entering owner. A nonreturning assembly tail
    // release-publishes Ready then parks without another stack or payload
    // access, which a Rust function epilogue cannot guarantee.
    // Audit: UNSAFE-2026-0036.
    #[cfg(any(feature = "irq-check", feature = "preempt"))]
    // SAFETY: The same winning owner and publication as the park path.
    // The run entry needs a stackless wait after Ready. Audit: UNSAFE-2026-0041.
    unsafe {
        crate::run::publish(TYRNE_BOOT.slots[id].as_ptr())
    }
    #[cfg(not(any(feature = "irq-check", feature = "preempt")))]
    // SAFETY: The assembly tail must not reuse this stack after Ready.
    // The winning peer supplies its own slot. Audit: UNSAFE-2026-0036.
    unsafe {
        tyrne_publish_ready(TYRNE_BOOT.slots[id].as_ptr())
    }
}

struct Board;

impl Board {
    /// # Safety
    ///
    /// Use only the validated EL1 HVC conduit with the fixed PSCI query
    /// set or a present, requested peer and matching physical entry/token.
    /// Audit: UNSAFE-2026-0037.
    // SAFETY: The masked coordinator supplies only validated PSCI operations
    // and owned peer entries. No safe instruction can perform the firmware
    // transfer or enforce its argument contract. Audit: UNSAFE-2026-0037.
    unsafe fn hvc(function: u64, arg: u64, entry: u64, token: u64) -> u64 {
        let result;
        // SAFETY: The coordinator has masked DAIF and installed the park
        // vector. DSB completes prior stores including device writes, the
        // implicit memory clobber preserves compiler order and the C ABI
        // clobbers cover SMCCC caller-saved registers. There is no safe
        // PSCI instruction in core. Audit: UNSAFE-2026-0037.
        unsafe {
            asm!("dsb sy", "hvc #0", inlateout("x0") function => result,
            in("x1") arg, in("x2") entry, in("x3") token, clobber_abi("C"), options(nostack));
        }
        result
    }
}

impl Platform for Board {
    fn probe(&self, function: u64, arg: u64) -> u64 {
        if !matches!(
            function,
            protocol::VERSION | protocol::FEATURES | protocol::AFFINITY_INFO
        ) {
            return u64::MAX;
        }
        // SAFETY: Read-only PSCI queries on the qualified board. Level
        // zero is selected for affinity. HVC requires assembly.
        // Audit: UNSAFE-2026-0037.
        unsafe { Self::hvc(function, arg, 0, 0) }
    }

    fn start(&self, id: u32) -> u64 {
        if id == 0
            || id >= TYRNE_BOOT.count.load(Ordering::Acquire)
            || id >= 4
            || TYRNE_BOOT.slots[id as usize].load(Ordering::Acquire) != protocol::REQUESTED
        {
            return u64::MAX;
        }
        let address = core::ptr::addr_of!(tyrne_secondary) as usize;
        let entry = kernel_va_to_phys(VirtAddr(address));
        // SAFETY: Only a checked present peer is requested, once. The
        // linker pins the aligned entry in executable RAM. No safe power
        // interface accepts physical code addresses. Audit: UNSAFE-2026-0037.
        unsafe {
            Self::hvc(
                protocol::CPU_ON,
                u64::from(id),
                entry.0 as u64,
                u64::from(id),
            )
        }
    }

    fn now(&self) -> u64 {
        let ticks;
        // SAFETY: EL1 virtual counter reads are enabled by the board.
        // ISB orders the sample. No safe intrinsic. Audit: UNSAFE-2026-0015.
        unsafe { asm!("isb", "mrs {}, cntvct_el0", out(reg) ticks, options(nostack)) };
        ticks
    }

    fn target_if_valid(&self, id: u32) -> Option<u32> {
        let bank = BANKS[id as usize].load(Ordering::Relaxed);
        if bank == 0
            || BANKS[..id as usize]
                .iter()
                .any(|b| b.load(Ordering::Relaxed) == bank)
        {
            return None;
        }
        let (begin, end) = stack(id as usize);
        let root = kernel_va_to_phys(VirtAddr(core::ptr::addr_of!(__boot_pt_l0_hh) as usize));
        let target = protocol::Layout {
            pc: tyrne_record_pc as *const () as u64,
            stack: begin as u64..end as u64,
            root: root.0 as u64,
            tcr: TCR_EL1_VALUE_HIGH_HALF | TCR_EL1_EPD0_BIT,
            mair: MAIR_EL1_VALUE,
            enable: SCTLR_EL1_MMU_ENABLE_MASK,
        }
        .target(id, report(id as usize))?;
        if TYRNE_BOOT.count.load(Ordering::Relaxed) > 1 {
            protocol::pinned_target(id, target)
        } else {
            Some(target)
        }
    }
}

fn reject_claim() -> ! {
    TYRNE_BOOT.rejected.store(1, Ordering::Release);
    reject()
}

/// Park on the same named path used by pre-admission trap vectors.
pub(crate) fn reject() -> ! {
    // SAFETY: This high position-independent loop only masks and waits.
    // Rust cannot provide its exact linked PC. Audit: UNSAFE-2026-0036.
    unsafe { tyrne_rejected() }
}

pub(crate) fn abort_primary(console: &crate::Pl011Uart) -> ! {
    reject_startup(console, b"tyrne: primary GIC startup failed\n")
}

fn abort(console: &crate::Pl011Uart) -> ! {
    reject_startup(console, b"tyrne: secondary startup failed\n")
}

fn reject_startup(console: &crate::Pl011Uart, cause: &[u8]) -> ! {
    TYRNE_BOOT.abort();
    #[cfg(any(feature = "irq-check", feature = "preempt"))]
    crate::run::abort_startup();
    tyrne_hal::Console::write_bytes(console, cause);
    reject()
}

/// Admit every core before reporting membership or allowing dispatch.
pub(crate) fn launch(count: u32, hz: u64, target: u32, console: &crate::Pl011Uart) {
    if !record(0, target, &crate::primary::require_primary()) {
        abort(console);
    }
    let saved: usize;
    // SAFETY: Both tables live in high executable text and are 2 KiB
    // aligned. DAIF stays masked. A startup trap must not recurse through
    // normal dispatch. Only EL1 assembly can select VBAR. Audit: UNSAFE-2026-0037.
    unsafe {
        asm!("mrs {old}, vbar_el1", "msr vbar_el1, {park}", "isb",
        old=out(reg) saved, park=in(reg) core::ptr::addr_of!(tyrne_park_vectors), options(nostack));
    }
    if !TYRNE_BOOT.admit(&Board, count, hz, protocol::STALL_POLLS) {
        // The invalid-token control requires a powered-on witness separate
        // from the stopped PC. Never issue this query before a real request.
        #[cfg(feature = "smp-bad-token")]
        if count == 2
            && TYRNE_BOOT.slots[1].load(Ordering::Acquire) == protocol::REQUESTED
            && Board.probe(protocol::AFFINITY_INFO, 1) == 0
        {
            tyrne_hal::Console::write_bytes(console, b"tyrne: rejected CPU 1 powered on\n");
        }
        abort(console);
    }
    // SAFETY: Restore the stable high primary vector saved above, after
    // admission with DAIF still masked. No safe intrinsic. Audit: UNSAFE-2026-0037.
    unsafe {
        asm!("msr vbar_el1, {}", "isb", in(reg) saved, options(nostack));
    }
    let (present, online) = TYRNE_BOOT.masks();
    for (id, marker) in BANKS.iter().take(count as usize).enumerate() {
        let bank = marker.load(Ordering::Relaxed);
        let [aff, target, pc, sp, el, mask, tcr, low, high, mair, ctl] = report(id);
        let (begin, end) = stack(id);
        let _ = writeln!(FmtWriter(console), "tyrne: core {id} ready aff={aff:#x} target={target:#x} pc={pc:#x} sp={sp:#x} stack={begin:#x}..{end:#x} el={el} daif={mask:#x} tcr={tcr:#x} ttbr0={low:#x} ttbr1={high:#x} mair={mair:#x} sctlr={ctl:#x} bank={bank:#x} present={present:#x} online={online:#x}");
    }
}
