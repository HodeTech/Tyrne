//! # tyrne-bsp-qemu-virt
//!
//! Board Support Package for QEMU's aarch64 `virt` machine — the primary
//! development target per [ADR-0004][adr-0004] and the BSP that every
//! Tyrne feature is first exercised against.
//!
//! This crate is the bootable binary: it provides the reset vector
//! (`_start`, assembled from `boot.s` via [`core::arch::global_asm!`]),
//! the Rust entry `kernel_entry`, a panic handler, and the hardware
//! implementations of the HAL traits. The A6 milestone demonstrates an
//! end-to-end IPC round trip: Task B registers as receiver on a capability-
//! gated endpoint, Task A sends a message, B replies, and A receives the
//! reply — proving the Phase A exit bar.
//!
//! The boot flow is documented in [`docs/architecture/boot.md`][boot-doc]
//! and the memory-layout decisions in [ADR-0012][adr-0012].
//!
//! [adr-0004]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0004-target-platforms.md
//! [adr-0012]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0012-boot-flow-qemu-virt.md
//! [boot-doc]: https://github.com/HodeTech/Tyrne/blob/main/docs/architecture/boot.md

#![no_std]
#![no_main]
// Trap and MMU paths must not acquire accidental panic-family calls. Deliberate
// fatal aborts and trusted boot/demo invariants have function-scoped exceptions.
#![deny(clippy::panic)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
// Binary crate: `pub` items serve the linker (`#[no_mangle]`) rather than
// external consumers; `unreachable_pub` is therefore expected throughout.
#![allow(unreachable_pub, reason = "binary crate; pub items are for the linker")]
// Under the `perf-bench` MEASUREMENT BUILD (T-029) the production workload —
// the cooperative demo, the task loader, GIC IRQ setup, the EL0 task — is
// compiled out (`kernel_main_high`'s `#[cfg]` split), so its support code,
// constants, and imports are intentionally unused. This allow is scoped to the
// feature via `cfg_attr` and therefore never affects the production
// (feature-off) build, whose dead-code posture stays fully `-D warnings`.
#![cfg_attr(
    feature = "perf-bench",
    allow(
        dead_code,
        unused_imports,
        reason = "measurement build compiles out the production workload"
    )
)]

use core::arch::global_asm;
use core::cell::UnsafeCell;
use core::fmt::Write;
mod primary;
#[cfg(feature = "memory-check")]
mod rendezvous;
#[cfg(any(feature = "irq-check", feature = "preempt"))]
mod run;
#[cfg(any(feature = "irq-check", feature = "preempt"))]
mod run_gate;
#[cfg(feature = "remote-ipc")]
mod wake;
use core::panic::PanicInfo;
use primary::{Owned, PerCore, Primary};
use tyrne_kernel::sync::IrqLock;

use tyrne_hal::mmu::vmsav8::TCR_EL1_EPD0_BIT;
use tyrne_hal::{Console, Cpu, FmtWriter, Timer};
use tyrne_hal::{PhysAddr, VirtAddr, KERNEL_HIGH_HALF_OFFSET, PAGE_SIZE};
use tyrne_kernel::cap::{CapHandle, CapObject, CapRights, Capability, CapabilityTable};
use tyrne_kernel::ipc::{IpcQueues, Message, RecvOutcome};
use tyrne_kernel::mm::{PhysFrameRange, Pmm};
use tyrne_kernel::obj::endpoint::{create_endpoint, Endpoint, EndpointArena};
use tyrne_kernel::obj::task::{create_task, Task, TaskArena};
use tyrne_kernel::obj::task_loader::{load_image, task_create_from_image};
use tyrne_kernel::sched::{
    ipc_recv_and_yield, ipc_send_and_yield, register_idle, start, yield_now, Scheduler,
};

use memory_layout::{KERNEL_IMAGE_START, PMM_EXTENT_END, PMM_EXTENT_START};

mod console;
mod cpu;
mod exceptions;
mod gic;
mod memory_layout;
mod mmu;
mod mmu_bootstrap;
#[cfg(feature = "mmu-range-test")]
mod mmu_range_test;
mod start_protocol;
mod startup;
mod syscall;

/// Feature-gated perf micro-bench (T-029). Compiled in only under `perf-bench`,
/// which turns the BSP into a measurement build (see [`perf_bench`]).
#[cfg(feature = "perf-bench")]
mod perf_bench;
#[cfg(all(feature = "perf-bench", feature = "debug-console"))]
mod perf_user_copy;

use console::Pl011Uart;
use cpu::QemuVirtCpu;
use gic::{QemuVirtGic, QEMU_VIRT_GIC_CPU_INTERFACE_BASE, QEMU_VIRT_GIC_DISTRIBUTOR_BASE};

// ─── Physical memory layout (T-017 / ADR-0035) ────────────────────────────────
//
// Per [ADR-0012] the QEMU virt machine ships 128 MiB of RAM at PA
// `0x4000_0000..0x4800_0000`; the kernel image is loaded by `-kernel` at
// `0x4008_0000` (i.e. the first 512 KiB of RAM is QEMU-firmware-reserved).
// The PMM manages this entire 128 MiB extent via a bitmap of one bit per
// `PAGE_SIZE` (4 KiB) frame: 32 768 frames → 4 096 bitmap bytes.
//
// At init time the BSP reserves: (1) the QEMU firmware region
// `[0x4000_0000, 0x4008_0000)`; (2) the kernel-image + `.bss` (which
// contains `.boot_pt` per T-016 / ADR-0027 §Decision outcome (a)) +
// boot-stack region `[0x4008_0000, __stack_top_aligned)`. Two
// reservations cover everything that must never be handed to a
// runtime caller.
//
// [ADR-0012]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0012-boot-flow-qemu-virt.md

/// PMM bitmap byte count: 32 768 frames / 8 bits = 4 096 bytes.
/// Sized at compile time per the BSP's static RAM extent; if the
/// extent changes (future Pi 4 BSP), this const grows accordingly
/// per the per-BSP-const-generic discipline of ADR-0035.
///
/// **Ceiling division** ensures the last byte is allocated even
/// when the managed frame count is not a multiple of 8 (per PR #26
/// round-1 review). For QEMU virt's 32 768 frames the result is
/// 4 096 bytes either way (32 768 is a multiple of 8); the ceiling
/// form is forward-defensive for future BSPs with non-multiple-of-8
/// frame counts.
const PMM_BITMAP_BYTES: usize = ((PMM_EXTENT_END - PMM_EXTENT_START) / PAGE_SIZE).div_ceil(8);
/// Reserved-range cache capacity. v1 has 2 ranges (firmware + kernel
/// image+bss+stack); 8 provides headroom for future BSP layouts
/// (DTB / ATF / ACPI / initrd / framebuffer reservations) without
/// forcing a recompile when more arrive.
const PMM_RESERVED_RANGES: usize = 8;

/// Concrete BSP-side PMM type alias.
type BspPmm = Pmm<PMM_BITMAP_BYTES, PMM_RESERVED_RANGES>;

/// MMIO base of the QEMU `virt` machine's PL011 UART.
///
/// Hardcoded per [ADR-0012][adr-0012]; each BSP carries its own
/// peripheral addresses. QEMU `virt` has exposed this address across
/// all versions the project targets.
///
/// [adr-0012]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0012-boot-flow-qemu-virt.md
const PL011_UART_BASE: usize = 0x0900_0000;

// The same BSP offset is passed to the linker. Match it against the
// bare-metal HAL offset that the direct map and migration use.
#[cfg(all(target_arch = "aarch64", target_os = "none"))]
const _: () = assert!(KERNEL_HIGH_HALF_OFFSET as u64 == memory_layout::KERNEL_LINK_OFFSET);

// Cargo can enable dependency features directly. Keep decoding and boot's
// capability grant in agreement with the declared BSP build intent.
const _: () = assert!(
    tyrne_kernel::syscall::SyscallNumber::decode(5).is_some() == cfg!(feature = "debug-console"),
    "BSP and kernel debug-console features must match; use the BSP debug-console feature"
);

// ─── Task-stack storage ───────────────────────────────────────────────────────

/// Aligned storage for one task's call stack.
///
/// `#[repr(C, align(16))]` guarantees the 16-byte sp alignment required by
/// AAPCS64 at every function-call boundary. The inner array is wrapped in
/// `UnsafeCell` so the static need not be `mut`; all access is still `unsafe`.
#[repr(C, align(16))]
struct TaskStack(UnsafeCell<[u8; 4096]>);

// SAFETY: Only CPU 0 registers these disjoint stacks, once per task.
// Secondary entry cannot name a task stack or resume a primary context.
// Rejected alternatives: wrapping in `Mutex` would add lock overhead and
// require a runtime or spin implementation. Making the static `mut` would
// expose the interior to safe code via `static mut` aliasing, which is
// worse. `UnsafeCell` with manual discipline is the standard bare-metal
// pattern and is the minimal wrapper that satisfies the `Sync` bound.
// Audit: UNSAFE-2026-0011.
unsafe impl Sync for TaskStack {}

impl TaskStack {
    const fn new() -> Self {
        Self(UnsafeCell::new([0u8; 4096]))
    }

    /// Return a pointer one past the end of the stack (the initial sp value).
    ///
    /// # Safety
    ///
    /// The caller must ensure this `TaskStack` outlives every task that uses it.
    unsafe fn top(&self) -> *mut u8 {
        primary::require_primary();
        // SAFETY: UnsafeCell deref is sound under the caller's
        // outlives-task contract (see `# Safety`) and single-core
        // cooperative scheduling; `add(4096)` is a one-past-end
        // sentinel, not an out-of-bounds dereference. Rejected
        // alternatives + full rationale live in UNSAFE-2026-0011's
        // 2026-04-23 Amendment (covers both the Sync marker and
        // `top()`'s pointer arithmetic under one audit entry).
        // Audit: UNSAFE-2026-0011.
        unsafe { (*self.0.get()).as_mut_ptr().add(4096) }
    }
}

/// Stack for task A.
static TASK_A_STACK: TaskStack = TaskStack::new();
/// Stack for task B.
static TASK_B_STACK: TaskStack = TaskStack::new();
/// Stack for the kernel idle task (ADR-0022). Sized the same as application
/// task stacks — the idle loop's `wfi` + `yield_now` path uses far less than
/// 4 KiB, but keeping a uniform `TaskStack` avoids a second static type just
/// for the idle path.
static TASK_IDLE_STACK: TaskStack = TaskStack::new();
/// Kernel stack (`SP_EL1`) for the first EL0 userspace task (T-028). The EL0
/// task's `console_write`/`task_exit` SVCs trap to EL1 and run the syscall
/// handler on this stack. The 4 KiB region backs the 800 bytes of SVC frames
/// and the handler, and satisfies `add_user_task`'s 16-byte-aligned `SP_EL1`
/// contract.
/// Reused as the EL0 bench task's `SP_EL1` under `perf-bench` (T-029 Phase 2).
static USER_TASK_STACK: TaskStack = TaskStack::new();

// ─── Global kernel state ──────────────────────────────────────────────────────

/// The cooperative scheduler, concrete over the QEMU BSP CPU type.
static SCHED: PerCore<core::cell::RefCell<Scheduler<QemuVirtCpu>>> = PerCore::new();

/// The CPU handle — needed by `yield_now` and IPC bridge to mask IRQs.
static CPU: PerCore<QemuVirtCpu> = PerCore::new();

/// One immutable controller handle per CPU. Only its owner may
/// acknowledge and complete interrupts on the banked interface.
static GIC: PerCore<QemuVirtGic> = PerCore::new();

/// The PL011 console — used by task functions for diagnostic output.
static CONSOLE: Primary<Pl011Uart> = Primary::new();

/// Boot-time `now_ns()` snapshot, written once by `kernel_main_high` after the
/// CPU is constructed and read by `task_a` to compute the boot-to-end
/// elapsed time. T-009 measurement scaffold; replaced by a richer
/// instrumentation surface when the first hypothesis-driven performance
/// review is conducted.
static BOOT_NS: Primary<u64> = Primary::new();

/// Complete allocation and loader transactions use one lock after
/// publication. Pre-publication fixtures have exclusive stack ownership.
static PMM: Primary<IrqLock<BspPmm>> = Primary::new();

// ─── AddressSpace infrastructure (T-018 / ADR-0028) ──────────────────────────

/// The `QemuVirtMmu` instance the activation hook + future cap-gated
/// `Mmu::map`/`unmap` paths invoke. `QemuVirtMmu` is zero-sized today
/// (`QemuVirtMmu::new()` is `const`); storing it in a `primary slot`
/// here gives the activation closure a stable address it can reach
/// from inside the scheduler's masked window.
static MMU: Primary<mmu::QemuVirtMmu> = Primary::new();

/// The address-space arena. v1 capacity `ADDRESS_SPACE_ARENA_CAPACITY`
/// (= 8) — bootstrap AS + headroom for future B5+ userspace ASes.
static AS_ARENA: Owned<tyrne_kernel::mm::AddressSpaceArena<mmu::QemuVirtMmu>> = Owned::new();

/// Bootstrap translation context supplied to the typed syscall fallback.
///
/// The fallback has an empty user-access window. Only a complete running
/// task's context supplies translations for a user-memory access.
static BOOTSTRAP_AS: Primary<mmu::QemuVirtAddressSpace> = Primary::new();

/// The bootstrap "AS authority" cap. Kernel-init's parent cap for any
/// `cap_create_address_space` invocation that wants to mint a new AS.
/// Stored as a `CapHandle` into [`BOOTSTRAP_AS_TABLE`] (the kernel-
/// init's cap table; distinct from `TABLE_A`/`TABLE_B` which are the
/// per-task tables for the IPC demo).
///
/// **Live as of T-019.** The task loader smoke at the end of
/// `kernel_main` reads this cap and passes it as `parent_as_cap` to
/// `task_loader::load_image`, which derives the loaded image's AS cap
/// from it (DERIVE rights granted at mint time below). The previous
/// `#[allow(dead_code)]` covering the "v1 demo creates no second AS"
/// state was removed when T-019 turned the cap into the live parent
/// authority for the loader's mint.
static BOOTSTRAP_AS_CAP: Primary<CapHandle> = Primary::new();

/// Kernel-init's capability table. Mirrors `TABLE_A`/`TABLE_B`'s
/// pattern but for the kernel-init context — holds the bootstrap AS
/// authority cap and (post-T-019) the loaded-image AS cap minted by
/// `task_loader::load_image`. B5+ will grow this with the kernel-init's
/// untyped / memory-region authority caps.
static BOOTSTRAP_AS_TABLE: Owned<CapabilityTable> = Owned::new();

// ─── Userland image (ADR-0029 format / ADR-0039 build pipeline) ───────────────

#[cfg(not(any(feature = "irq-check", feature = "preempt")))]
const HELLO: &[u8] = include_bytes!(env!("TYRNE_HELLO_IMAGE"));

/// The real B6 "hello" userspace image: the raw-flat (`rust-objcopy -O binary`)
/// output of the `tyrne-userland-hello` crate, embedded at compile time per
/// [ADR-0039][adr-0039]. Entry at offset 0 ([ADR-0029][adr-0029] raw-flat
/// format), mapped `USER | EXECUTE` by the loader. It replaces the B4/T-019
/// hand-coded `mov w0, #42; ret` placeholder.
///
/// **Build dependency:** produced by `tools/build-userland.sh` (which the
/// BSP `build.rs` requires to have run — it rejects the build if the profile image is
/// absent) before `cargo kernel-build`. `tools/smoke.sh` and the CI
/// kernel-build job both run that script first.
///
/// The ordinary demo runs the embedded image at EL0 (T-028).
///
/// [adr-0029]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0029-initial-userspace-image-format.md
/// [adr-0039]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0039-userland-build-pipeline.md
#[cfg(not(any(feature = "irq-check", feature = "preempt")))]
// SAFETY: The single immutable export names exactly the flat image bytes.
// A mangled slice would expose only a pointer and length to the independent
// ELF verifier. No assembly writes this range. Audit: UNSAFE-2026-0046.
#[unsafe(export_name = "tyrne_userspace_image")]
static USERSPACE_IMAGE: [u8; HELLO.len()] = {
    let mut bytes = [0; HELLO.len()];
    bytes.copy_from_slice(HELLO);
    bytes
};

/// Base VA the loader places the image at — userspace VA range per
/// [ADR-0027 §Decision outcome (a)][adr-0027]'s `TTBR0_EL1` range.
/// `0x0080_0000` (8 MiB) is a pragmatic, page-aligned userspace VA:
/// well clear of the null-page guard region used to trap dereferences,
/// far below `USERSPACE_VA_LIMIT` (= `1 << 48`) so no overflow concern
/// arises for placeholder-sized image+stack spans, and structurally
/// aligned at the 8 MiB boundary which simplifies any mental arithmetic
/// reading the smoke trace. Hard-coded for the placeholder blob; B6's
/// `userland` linker script picks the real VA.
///
/// [adr-0027]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0027-kernel-virtual-memory-layout.md
const USERSPACE_IMAGE_BASE_VA: usize = 0x0080_0000;

// Trusted A64: add x0, x0, #1 / b .-4. No memory, calls or authority.
#[cfg(feature = "irq-check")]
static USERSPACE_IMAGE: &[u8] = &[0x00, 0x04, 0x00, 0x91, 0xff, 0xff, 0xff, 0x17];

#[cfg(feature = "preempt")]
static USERSPACE_IMAGE: &[u8] = run::MIXED;

/// Stack region size in `PAGE_SIZE`-multiples. Minimum 1; v1's
/// placeholder never pushes to its stack but the loader requires a
/// non-zero stack region (and the future `task_create_from_image`
/// wrapper needs a defined `sp`).
const USERSPACE_STACK_PAGES: usize = 1;

/// Under exclusive boot ownership check both generations, the Task's
/// binding and root uniqueness before touching a context or ready queue.
fn preflight_user(
    here: &primary::Access,
    task: tyrne_kernel::obj::TaskHandle,
    space: tyrne_kernel::mm::AddressSpaceHandle,
) {
    assert_eq!(
        tyrne_kernel::obj::task::get_task(&TASK_ARENA.borrow(here), task)
            .map(Task::address_space_handle),
        Some(space)
    );
    assert!(tyrne_kernel::mm::unique_root(
        &AS_ARENA.borrow(here),
        MMU.get(here),
        space
    ));
}

/// Switch the low half only after verifying the selected task against
/// both live arenas. Never install the privileged bootstrap identity root.
fn activation(here: &primary::Access) -> impl FnOnce(tyrne_kernel::sched::DispatchTarget) + '_ {
    move |target| {
        // The scheduler already validated current before releasing its
        // exclusive borrow. Only the copied pair reaches the arena checks.
        if tyrne_kernel::obj::task::get_task(&TASK_ARENA.borrow(here), target.task)
            .map(Task::address_space_handle)
            != Some(target.space)
        {
            cpu::park();
        }
        let arena = AS_ARENA.borrow(here);
        let Some(space) = tyrne_kernel::mm::get_address_space(&arena, target.space) else {
            cpu::park();
        };
        if target.space == tyrne_kernel::mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE {
            mmu::activate_empty();
        } else {
            tyrne_hal::Mmu::activate(MMU.get(here), space.inner());
        }
    }
}

// ─── IPC infrastructure ───────────────────────────────────────────────────────

/// Endpoint arena — the kernel-object pool backing the IPC demo endpoint.
static EP_ARENA: Owned<EndpointArena> = Owned::new();

/// IPC queue state for all endpoint slots.
static IPC_QUEUES: Owned<IpcQueues> = Owned::new();

/// Task A's capability table — contains Task A's cap on the demo endpoint.
static TABLE_A: Owned<CapabilityTable> = Owned::new();

/// Task B's capability table — contains Task B's cap on the demo endpoint.
static TABLE_B: Owned<CapabilityTable> = Owned::new();

/// Task A's endpoint capability handle (index into `TABLE_A`).
#[cfg(not(feature = "perf-bench"))]
static EP_CAP_A: Primary<CapHandle> = Primary::new();

/// Task B's endpoint capability handle (index into `TABLE_B`).
#[cfg(not(feature = "perf-bench"))]
static EP_CAP_B: Primary<CapHandle> = Primary::new();

// ─── Syscall-boundary fail-closed fallback table (T-026 / gate #3) ────────────

/// A verified execution context without authority receives this empty
/// table. Stale execution identity or root stops before dispatch.
static FAILCLOSED_TABLE: Owned<tyrne_kernel::syscall::FailClosedTable> = Owned::new();

/// The first EL0 userspace task's own capability table (T-028). An enabled
/// `debug-console` feature seeds the hello capability at slot 0, generation 0.
/// `add_user_task` binds this table so `syscall_entry` resolves the task's
/// `console_write` against **its own** caps (gate #3 / T-026). BSP-owned; the
/// scheduler only records the `*mut` per [ADR-0021]. Distinct from the
/// kernel-side `BOOTSTRAP_AS_TABLE` (which holds the AS + Task management caps).
/// Under `perf-bench` (T-029 Phase 2) it is the EL0 bench task's table, seeded
/// **empty** — the bench's rejected no-op `svc` touches no capability.
static USER_TASK_TABLE: Owned<CapabilityTable> = Owned::new();

/// Task identity and AS registration remain live through every SVC and
/// switch. Exit reserves the retired slot until the end of this boot.
static TASK_ARENA: Owned<TaskArena> = Owned::new();

// ─── Idle task ────────────────────────────────────────────────────────────────

/// Kernel idle task — runs when no application task is ready.
///
/// Per [ADR-0022] (idle-task ownership) + [ADR-0026] (idle dispatch via
/// fallback slot, supersedes ADR-0022's *idle-task-location* axis), the
/// BSP owns the idle entry function and registers it via [`register_idle`]
/// rather than [`Scheduler::add_task`]. The loop body is
/// `cpu.wait_for_interrupt()` + `yield_now`. ADR-0055 keeps IRQs masked.
/// If WFI returns, retry selection. There is no cooperative timer wake
/// guarantee. The dispatcher consults the idle
/// fallback slot only when [`Scheduler::ready`] is empty, so idle never
/// displaces a real Ready task — the structural fix for the 2026-05-06
/// QEMU smoke regression where round-robin FIFO had selected idle ahead
/// of a just-unblocked receiver.
///
/// In v1's cooperative IPC demo, idle's loop body executes only when both
/// application tasks are simultaneously blocked on IPC. The demo's flow
/// keeps at least one of `task_a` / `task_b` Ready at every step, so idle
/// is structurally unreachable in the demo path.
///
/// A workload needing asynchronous wake must use the run vectors.
///
/// Full IPC-graph deadlock (every task blocked + no wake source ever
/// fires) is visible today as "idle waiting forever", not a panic — the
/// kernel stays live; typed `SchedError::Deadlock` is reachable only if
/// the BSP did not register idle at all (i.e. `register_idle` was not
/// called before `start`).
///
/// [ADR-0022]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0022-idle-task-and-typed-scheduler-deadlock.md
/// [ADR-0026]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0026-idle-dispatch-fallback.md
#[allow(
    clippy::expect_used,
    reason = "trusted idle task runs only after scheduler start; NoCurrentTask is a BSP invariant violation"
)]
fn idle_entry() -> ! {
    let here = crate::primary::require_primary();
    // SAFETY: CPU is fully initialised in `kernel_entry` before `start()`;
    // the handle is immutable after publication.
    // Audit: UNSAFE-2026-0010.
    let cpu = CPU.get(&here);
    loop {
        // No cooperative interrupt producer. Recheck on any return.
        cpu.wait_for_interrupt();
        // SAFETY: per ADR-0021 — `SCHED.as_mut_ptr()` uses stable storage
        // (UNSAFE-2026-0013); idle's stack frame holds no `&mut` to
        // any shared state across the cooperative switch. `yield_now`
        // can only return `Err(NoCurrentTask)`, which is impossible once
        // the scheduler has started. Audit: UNSAFE-2026-0014.
        unsafe {
            yield_now(SCHED.as_mut_ptr(&here), cpu, activation(&here))
                .expect("idle: yield_now failed");
        }
    }
}

// ─── Task B ───────────────────────────────────────────────────────────────────

/// IPC demo — receiver side. Registers as receiver on the endpoint, waits for
/// Task A's message, then sends a reply and yields to Task A. Control does not
/// return from that final yield in the v1 single-round demo: Task A's
/// `ipc_recv_and_yield` picks up the reply without blocking and runs to its
/// own spin loop. The tail-end `loop { spin_loop() }` therefore satisfies the
/// `fn() -> !` return type but is structurally unreachable.
#[cfg(not(feature = "perf-bench"))]
#[allow(
    clippy::expect_used,
    clippy::panic,
    reason = "trusted one-round IPC demo aborts on violated static capability/scheduler setup or protocol invariants"
)]
fn task_b() -> ! {
    let here = crate::primary::require_primary();
    // SAFETY: CONSOLE is fully initialised in `kernel_entry` before `start()`;
    // the handle is immutable after publication.
    // Audit: UNSAFE-2026-0010.
    let console = CONSOLE.get(&here);
    let mut w = FmtWriter(console);
    let _ = writeln!(w, "tyrne: task B \u{2014} waiting for IPC");

    // Register as receiver on the endpoint. If no sender is ready, blocks and
    // yields to Task A. Resumes when Task A delivers a message.
    //
    // SAFETY: per ADR-0021 — every `*mut` here is produced by
    // `PerCore` for SCHED and `Owned` for the other stable slots.
    // `ipc_recv_and_yield` itself takes raw pointers
    // and only creates momentary `&mut`s strictly outside its
    // `cpu.context_switch` window (per the scheduler module's shared safety
    // contract). The four statics (`SCHED`, `EP_ARENA`, `IPC_QUEUES`,
    // `TABLE_B`) refer to distinct referents. `CPU` is accessed via `&`, an
    // immutable borrow which is always aliasing-safe. No `&mut` in this
    // task's stack frame crosses the cooperative switch — this is the
    // pattern that retires UNSAFE-2026-0012. Audit: UNSAFE-2026-0014.
    let recv_outcome = unsafe {
        ipc_recv_and_yield(
            SCHED.as_mut_ptr(&here),
            CPU.get(&here),
            EP_ARENA.as_mut_ptr(&here),
            IPC_QUEUES.as_mut_ptr(&here),
            TABLE_B.as_mut_ptr(&here),
            *EP_CAP_B.get(&here),
            activation(&here),
        )
        .expect("task B: ipc_recv failed")
    };

    let RecvOutcome::Received { msg, .. } = recv_outcome else {
        panic!("task B: expected Received outcome from ipc_recv_and_yield")
    };

    // SAFETY: CONSOLE initialised in kernel_entry; primary-only cooperative. Audit: UNSAFE-2026-0010.
    let console = CONSOLE.get(&here);
    let mut w = FmtWriter(console);
    let _ = writeln!(
        w,
        "tyrne: task B \u{2014} received IPC (label=0x{:x}); replying",
        msg.label
    );

    // Send reply. Since Task A is in the ready queue (not yet blocked on recv),
    // this transitions the endpoint to SendPending and returns Enqueued — no
    // auto-yield. An explicit yield_now follows so Task A can collect the reply.
    let reply = Message {
        label: 0xBBBB,
        params: [0; 3],
    };
    // SAFETY: per ADR-0021 — same raw-pointer discipline as the
    // `ipc_recv_and_yield` call above. `yield_now` follows the same shared
    // safety contract — caller-side never materialises a `&mut` across the
    // switch. Audit: UNSAFE-2026-0014.
    unsafe {
        ipc_send_and_yield(
            SCHED.as_mut_ptr(&here),
            CPU.get(&here),
            EP_ARENA.as_mut_ptr(&here),
            IPC_QUEUES.as_mut_ptr(&here),
            TABLE_B.as_mut_ptr(&here),
            *EP_CAP_B.get(&here),
            reply,
            None,
            activation(&here),
        )
        .expect("task B: ipc_send reply failed");

        // Yield explicitly so Task A can receive the reply that was just queued
        // as SendPending. Without this yield, A's ipc_recv_and_yield would never
        // run (cooperative scheduling; B never blocks again after the send).
        // `yield_now` only errors with `NoCurrentTask`, which cannot happen
        // once the scheduler has started.
        yield_now(SCHED.as_mut_ptr(&here), CPU.get(&here), activation(&here))
            .expect("task B: yield_now after reply failed");
    }

    // Unreachable in the v1 single-round demo — see the task_b doc comment.
    // The loop satisfies `fn() -> !`; Task A's `ipc_recv_and_yield` runs to
    // its own spin loop without yielding back, so no further Task B code
    // executes. A post-reply epilogue would require either a dedicated
    // rendezvous (e.g. a completion notification) or an extra yield from
    // Task A, both out of scope for A6.
    loop {
        core::hint::spin_loop();
    }
}

// ─── Task A ───────────────────────────────────────────────────────────────────

/// IPC demo — initiator side. Sends a message to Task B, then waits for
/// the reply. On receiving the reply, prints the Phase A completion banner.
#[cfg(not(feature = "perf-bench"))]
#[allow(
    clippy::expect_used,
    clippy::panic,
    reason = "trusted one-round IPC demo aborts on violated static capability/scheduler setup or protocol invariants"
)]
fn task_a() -> ! {
    let here = crate::primary::require_primary();
    // SAFETY: CONSOLE initialised in kernel_entry; primary-only cooperative.
    // Audit: UNSAFE-2026-0010.
    let console = CONSOLE.get(&here);
    console.write_bytes(b"tyrne: task A -- sending IPC\n");

    let msg = Message {
        label: 0xAAAA,
        params: [1, 2, 3],
    };

    // Send to Task B. Because the scheduler adds B before A, B has already
    // called ipc_recv_and_yield and is in RecvWaiting state. The send delivers
    // immediately and makes B ready. The first EL0 task is ahead of B in the
    // FIFO, so it runs and exits before B collects the message.
    //
    // SAFETY: per ADR-0021 — same raw-pointer discipline as task_b.
    // Audit: UNSAFE-2026-0014.
    unsafe {
        ipc_send_and_yield(
            SCHED.as_mut_ptr(&here),
            CPU.get(&here),
            EP_ARENA.as_mut_ptr(&here),
            IPC_QUEUES.as_mut_ptr(&here),
            TABLE_A.as_mut_ptr(&here),
            *EP_CAP_A.get(&here),
            msg,
            None,
            activation(&here),
        )
        .expect("task A: ipc_send failed");
    }

    // Task A resumes here after B delivered the reply. The endpoint is now in
    // SendPending (B's reply). Calling ipc_recv_and_yield collects it immediately
    // without blocking (SendPending → Received → Idle).
    //
    // SAFETY: per ADR-0021 — same raw-pointer discipline as task_b's
    // ipc_recv_and_yield call. Audit: UNSAFE-2026-0014.
    let reply_outcome = unsafe {
        ipc_recv_and_yield(
            SCHED.as_mut_ptr(&here),
            CPU.get(&here),
            EP_ARENA.as_mut_ptr(&here),
            IPC_QUEUES.as_mut_ptr(&here),
            TABLE_A.as_mut_ptr(&here),
            *EP_CAP_A.get(&here),
            activation(&here),
        )
        .expect("task A: ipc_recv (reply) failed")
    };

    let RecvOutcome::Received { msg: reply, .. } = reply_outcome else {
        panic!("task A: expected Received outcome from reply ipc_recv_and_yield")
    };

    // SAFETY: CONSOLE initialised in kernel_entry; primary-only cooperative. Audit: UNSAFE-2026-0010.
    let console = CONSOLE.get(&here);
    let mut w = FmtWriter(console);
    let _ = writeln!(
        w,
        "tyrne: task A \u{2014} received reply (label=0x{:x}); done",
        reply.label
    );
    console.write_bytes(b"tyrne: all tasks complete\n");

    // T-009 measurement: print boot-to-end elapsed time. Uses `now_ns` on
    // the live Timer impl and the BOOT_NS snapshot taken in `kernel_main_high`.
    // `saturating_sub` is defensive — the hardware counter is monotonic so
    // `now >= boot_ns` always holds, but the saturating form makes the
    // subtraction's correctness obvious to a reader scanning for overflow
    // hazards.
    //
    // SAFETY: CPU and BOOT_NS were both initialised in `kernel_entry`
    // before `start()`; primary-only cooperative scheduling prevents any
    // concurrent writer. Audit: UNSAFE-2026-0010.
    let elapsed_ns = {
        let cpu = CPU.get(&here);
        let boot_ns = *BOOT_NS.get(&here);
        cpu.now_ns().saturating_sub(boot_ns)
    };
    let _ = writeln!(w, "tyrne: boot-to-end elapsed = {elapsed_ns} ns",);

    loop {
        core::hint::spin_loop();
    }
}

// ─── Boot entry ───────────────────────────────────────────────────────────────

// Reset entry (`_start`). See `boot.s` and `docs/architecture/boot.md`.
// SAFETY: The linker keeps a unique physical entry. Reset provides no
// Rust stack or initialized statics. Only assembly can establish masked
// EL1 and the initial SP before Rust. Audit: UNSAFE-2026-0017.
global_asm!(include_str!("boot.s"));

// EL1 exception vector table (`tyrne_vectors`). See `vectors.s` and
// `docs/architecture/exceptions.md`. Audit: UNSAFE-2026-0020.
// SAFETY: The aligned VBAR table owns its exception slots exclusively.
// A Rust prologue would change the saved context. Audit: UNSAFE-2026-0020.
global_asm!(include_str!("vectors.s"));

extern "C" {
    /// Symbol exported by `vectors.s`; resolves to the 2 KiB-aligned
    /// base of the EL1 vector table. Written to `VBAR_EL1` once at
    /// boot.
    static tyrne_vectors: u8;

    /// Permanent reservation spanning all boot tables and stacks.
    static __boot_pt_start: u8;
    static __boot_pt_end: u8;
    static __empty_l0: u8;
    static __secondary_stacks: u8;
    static __stack_bottom: u8;
    static __stack_top: u8;

    /// L0 root translation-table frame, reserved in `linker.ld`'s
    /// `.bss` section by T-016. `mmu_bootstrap()` populates it with
    /// the bootstrap kernel mappings and installs it in `TTBR0_EL1`.
    /// High-half boot wraps the populated, reserved frame after retiring
    /// that translation regime. The existing-root wrapper preserves the
    /// descriptors required by ADR-0028 §Simulation row 0.
    static __boot_pt_l0: [u64; 512];
}

/// Mask of the low 4 GiB of physical address space — the bound on the QEMU
/// virt kernel image PA. The migration `br`/`VBAR` targets are derived by
/// masking a symbol address to this and OR-ing [`KERNEL_HIGH_HALF_OFFSET`]; a
/// future BSP with an image PA ≥ 4 GiB (e.g. Pi 4) must revisit this + the
/// offset (see [`high_half_alias`] + the linker.ld / `KERNEL_HIGH_HALF_OFFSET`
/// forward-notes).
const KERNEL_IMAGE_PA_MASK: usize = 0xFFFF_FFFF;

/// Compute the high-half image alias of a kernel-symbol address, for the
/// boot-time migration's `MSR VBAR_EL1` / `br` targets.
///
/// Masking the low 32 bits recovers the symbol's **PA** whether the compiler
/// materialised it PC-relative (low, while `kernel_entry` runs at the low
/// physical alias) or absolute (high); OR-ing [`KERNEL_HIGH_HALF_OFFSET`] then
/// yields its high-half VA. Correct only while the image PA is below 4 GiB —
/// the `debug_assert!` fails fast (in debug builds) if `addr` is neither a low
/// PA nor its exact high-half alias, which would mean the image escaped the
/// low-4 GiB window the mask assumes.
#[inline]
fn high_half_alias(addr: usize) -> usize {
    let pa = addr & KERNEL_IMAGE_PA_MASK;
    debug_assert!(
        addr == pa || addr == (KERNEL_HIGH_HALF_OFFSET | pa),
        "migration: symbol address is neither a low PA nor its high-half alias \
         — the kernel image PA must be < 4 GiB (KERNEL_IMAGE_PA_MASK)",
    );
    KERNEL_HIGH_HALF_OFFSET | pa
}

/// Low-half boot entry — the `_start` (`boot.s`) branch target.
///
/// Runs at the LOW physical alias of the kernel image with the MMU off (the
/// linker forces the ELF entry to the physical address of `_start`; see
/// [`linker.ld`] + [ADR-0033]). It enables the low-identity MMU, builds the
/// high-half (`TTBR1_EL1`) tables, then performs the boot-time high-half
/// migration: install the high vectors, rebase `SP` to the high stack alias,
/// and branch the PC into [`kernel_main_high`] (the high-half image alias).
/// It never returns.
///
/// Only PC-relative-safe, identity-mapped work happens here (early
/// diagnostics via a throwaway low-MMIO console, the MMU bring-up, the
/// migration asm). Everything that takes a `&'static`/function-pointer
/// address (the `primary slot` publishes, `create_task`, the scheduler) lives
/// in [`kernel_main_high`] so those absolute addresses resolve HIGH and stay
/// reachable once `TTBR0_EL1` is freed for userspace.
///
/// [ADR-0033]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0033-kernel-high-half-migration.md
/// [`linker.ld`]: https://github.com/HodeTech/Tyrne/blob/main/bsp-qemu-virt/linker.ld
///
/// # Safety
///
/// Only the reset stub may enter once, with BSS clear, a valid primary
/// stack and masked EL1 at the physical alias before MMU initialization.
// SAFETY: The reset stub establishes these invariants before the unique
// C ABI entry. Safe Rust cannot establish the linked physical entry point
// or enforce single execution. Audit: UNSAFE-2026-0017.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kernel_entry(reset_el: u64) -> ! {
    // ── Early diagnostics (low identity) ──────────────────────────────────────
    //
    // A throwaway console at the LOW PL011 MMIO base (identity-mapped while
    // the migration has not yet run). The persistent `CONSOLE` primary slot is
    // constructed with the HIGH device-MMIO alias only after the migration,
    // in `kernel_main_high`.
    //
    // SAFETY: 0x0900_0000 is the well-known QEMU virt PL011 UART MMIO base,
    // exclusively owned by this kernel in v1, identity-mapped pre-migration.
    // Audit: UNSAFE-2026-0001.
    let early_console = unsafe { Pl011Uart::new(PL011_UART_BASE) };
    early_console.write_bytes(b"tyrne: hello from kernel_main\n");

    // ── Exception vector install — T-012 (must run before mmu_bootstrap) ──────
    //
    // `mmu_bootstrap`'s Step 3 is the only point in v1 where a fault
    // is plausible *before* steady-state code paths take over: a typo
    // in any descriptor or system-register value would surface as a
    // Translation / Permission Fault on the next instruction-fetch
    // after `SCTLR.M = 1` (per ADR-0027 §Simulation §Step 3).
    // Installing VBAR_EL1 first means such a fault goes to the
    // panic-class vector (which writes to UART and halts) rather
    // than fetching from VBAR's reset value (silent hang). System-
    // register writes are MMU-independent, so this step is safe to
    // run pre-MMU.
    //
    // Limit of this defence (recorded by 2026-05-09 review-round
    // Axis 4): the panic vector itself fetches from PA `tyrne_vectors`
    // and writes diagnostic output to the PL011 UART. If the bad
    // descriptor lives in `L2_high[0]` (kernel image — covers
    // `0x4000_0000..0x4020_0000`, which contains the panic vector
    // itself) or `L2_low[72]` (the 2 MiB block containing the PL011
    // UART at `0x0900_0000`), the fault produces a recursive trap
    // (silent hang) that pre-installing VBAR_EL1 cannot rescue. The
    // defence covers ~80 % of the descriptor-error failure surface;
    // the remaining 20 % is caught by the host-tested encoders + the
    // §Simulation table review discipline.

    // SAFETY: `tyrne_vectors` is exported by src/vectors.s as the
    // 2 KiB-aligned base of the EL1 vector table. `MSR VBAR_EL1, x`
    // is privileged at EL1 (always available); the write does not
    // mutate any other state and `options(nostack, nomem)` is correct
    // (the asm reads no memory, writes no stack). Audit: UNSAFE-2026-0020.
    unsafe {
        let vbar_addr = core::ptr::addr_of!(tyrne_vectors) as u64;
        core::arch::asm!(
            "msr vbar_el1, {0}",
            "isb",
            in(reg) vbar_addr,
            options(nostack, nomem),
        );
    }

    // ── MMU activation — T-016 / ADR-0027 ─────────────────────────────────────
    //
    // Activates the MMU with the v1 identity-mapped layout per
    // ADR-0027 §Decision outcome (a). After this call returns, every
    // subsequent load and instruction-fetch goes through the live
    // translation regime; MMIO accesses go through the device-nGnRnE
    // mapping installed for `0x0800_0000..0x0920_0000` (GIC + UART).
    // GIC `init` and the timer banner therefore *follow* this call so
    // their MMIO writes inherit the device attributes.

    // SAFETY: called exactly once per boot, at EL1, with `.boot_pt`
    // pre-zeroed by `_start`'s BSS-zero loop, before any subsequent
    // MMIO step (GIC init, timer banner). The kernel image lives at
    // PA `0x4008_0000` and is identity-covered by L2_high[0..64].
    // Audit: UNSAFE-2026-0022 (page-table writes) + UNSAFE-2026-0023
    // (system-register writes — MAIR/TCR/TTBR/SCTLR) +
    // UNSAFE-2026-0024 (TLB / I-cache invalidate asm).
    unsafe {
        mmu_bootstrap::mmu_bootstrap();
    }
    early_console.write_bytes(b"tyrne: mmu activated\n");

    // ── High-half table build — T-022 / ADR-0033 §Simulation rows 0-1 ─────────
    //
    // Build the TTBR1_EL1 tables and enable TTBR1 walks (EPD1 1→0). Both
    // translation regimes are live on return; the kernel still executes low.
    //
    // SAFETY: called once, at EL1, after `mmu_bootstrap` (the shared L2 tables
    // + the low-identity MMU are live) and before the migration trampoline.
    // Audit: UNSAFE-2026-0022 / 0023 (Amendments).
    unsafe {
        mmu_bootstrap::high_half_activate();
    }

    // ── Boot-time high-half migration — T-022 / ADR-0033 §Simulation row 2 ────
    //
    // Install the high VBAR (so a fault on the first high fetch vectors to a
    // mapped handler), rebase SP to the high stack alias, and branch the PC
    // into the high-half image (`kernel_main_high`). The low identity stays
    // live (TTBR0 is freed inside `kernel_main_high`), DAIF is masked (since
    // `_start`), and no `primary slot` holds a low VA yet, so the few pre-`br`
    // instructions cannot brick. The high targets are derived by masking the
    // (PC-relative-resolved) address to its physical part and OR-ing the
    // high-half offset, so the computation is correct regardless of how the
    // compiler materialises the symbol addresses.
    let high_vbar = high_half_alias(core::ptr::addr_of!(tyrne_vectors) as usize);
    let high_entry = high_half_alias(kernel_main_high as *const () as usize);
    // SAFETY: the absolute-jump migration trampoline (ADR-0033 §Simulation
    // row 2). `MSR VBAR_EL1` to the high vector base (mapped PXN=0 in TTBR1) +
    // `ISB` so high vectors are live before the branch; `add sp, sp, off`
    // rebases SP to the high alias of the same boot stack; `br` crosses the PC
    // from the low identity to the high-half image alias. Both regimes are
    // live across the branch and DAIF is masked, so the crossing cannot fault.
    // `options(noreturn)`: control never returns (kernel_main_high is `-> !`),
    // so changing SP here is sound. Audit: UNSAFE-2026-0031.
    unsafe {
        core::arch::asm!(
            "msr vbar_el1, {vbar}",
            "isb",
            "add sp, sp, {off}",
            "br  {entry}",
            vbar = in(reg) high_vbar,
            off = in(reg) KERNEL_HIGH_HALF_OFFSET,
            entry = in(reg) high_entry,
            in("x0") reset_el,
            options(noreturn),
        );
    }
}

/// High-half kernel main — the migration trampoline's branch target.
///
/// Entered via `br` from [`kernel_entry`] with the PC, `SP`, and `VBAR_EL1`
/// all resolving through the high half (`TTBR1_EL1`). Frees `TTBR0_EL1` (the
/// low identity) for per-task userspace, then runs the full boot sequence
/// (console / CPU / PMM / address space / loader / IPC / syscall smoke /
/// scheduler) at high-half addresses. Never returns.
///
/// `#[inline(never)]` + `#[unsafe(no_mangle)]` keep it a stable, addressable
/// symbol — `kernel_entry` takes its address to compute the migration branch
/// target.
///
/// # Panics
///
/// Panics if any kernel-object allocation or capability-table operation
/// fails; all capacities are statically bounded and the demo uses far fewer
/// objects than the limits, so in practice none of these branches are
/// reachable.
// SAFETY: The migration stub alone enters this unique target with high
// aliases and SP installed. Rust cannot establish the absolute branch
// target across the translation switch. Audit: UNSAFE-2026-0017.
#[unsafe(no_mangle)]
#[inline(never)]
#[allow(
    clippy::too_many_lines,
    reason = "BSP boot sequence is intentionally linear top-to-bottom for auditability — splitting into helpers obscures the order each phase depends on (per docs/standards/bsp-boot-checklist.md)"
)]
#[allow(
    clippy::expect_used,
    clippy::panic,
    reason = "one-shot BSP boot aborts if trusted static image, capacity, or kernel-object setup invariants fail"
)]
extern "C" fn kernel_main_high(reset_el: u64) -> ! {
    let here = crate::primary::require_primary();
    // ── Free TTBR0 — the low identity — T-022 / ADR-0033 §Simulation row 3 ────
    //
    // SP was rebased to the high alias by the migration trampoline, so this
    // function's frame is already high. Null `TTBR0_EL1`, set `EPD0 = 1`
    // (disable TTBR0 walks until a per-task AS activates), and flush stale low
    // translations. After this the kernel is structurally absent from the low
    // half — `TTBR0_EL1` is free for userspace.
    //
    // SAFETY: register-only writes (no table-memory mutation, so no `DSB`
    // before the `TLBI` is required). `MSR TTBR0_EL1, xzr` + `ISB`; set `EPD0`
    // via a read-modify-write of `TCR_EL1` + `ISB`; `TLBI VMALLE1` + `DSB ISH`
    // + `ISB` to drop and complete the stale low translations.
    // Audit: UNSAFE-2026-0023 / 0024 (Amendments) + UNSAFE-2026-0031.
    unsafe {
        core::arch::asm!(
            "msr ttbr0_el1, xzr",
            "isb",
            "mrs {t}, tcr_el1",
            "orr {t}, {t}, {epd0}",
            "msr tcr_el1, {t}",
            "isb",
            "tlbi vmalle1",
            "dsb ish",
            "isb",
            epd0 = in(reg) TCR_EL1_EPD0_BIT,
            t = out(reg) _,
            options(nostack, nomem),
        );
    }

    // ── Hardware setup (high-half device MMIO) ────────────────────────────────
    //
    // The console + GIC now reach the PL011 / GIC registers through the HIGH
    // device-MMIO alias (`phys_to_kernel_va`) — the low identity is gone.
    //
    // SAFETY: the PL011 UART reached via its high-half alias is the same
    // device, exclusively owned in v1. Audit: UNSAFE-2026-0001.
    let console =
        unsafe { Pl011Uart::new(tyrne_hal::phys_to_kernel_va(PhysAddr(PL011_UART_BASE)).0) };
    // SAFETY: constructed exactly once; primary only; we are at EL1 (the EL
    // drop completed in boot.s). See QemuVirtCpu::new # Safety. Audit: UNSAFE-2026-0006.
    let cpu = unsafe { QemuVirtCpu::new() };

    // SAFETY: single-core; no concurrent writer exists before `start()`.
    // Audit: UNSAFE-2026-0010.
    CONSOLE.init(console);
    CPU.init(&here, cpu);
    // SAFETY: CONSOLE / CPU written just above. Audit: UNSAFE-2026-0010.
    let console = CONSOLE.get(&here);
    // SAFETY: as above. Audit: UNSAFE-2026-0010.
    let cpu = CPU.get(&here);

    console.write_bytes(b"tyrne: high-half active\n");

    // ── boot_ns snapshot (T-016 / ADR-0027; post-migration per ADR-0033) ──────
    //
    // `cpu.now_ns()` reads `CNTVCT_EL0` (system register, MMU-independent).
    // Sampled just after the high-half migration so the boot-to-end baseline
    // measures the high-half steady state. NOTE: this excludes BOTH
    // `mmu_bootstrap` (MMU activation, ~< 100 µs — which the pre-T-022 boot_ns
    // deliberately *included*) and the migration (~ a few µs), so the metric's
    // meaning shifted vs the pre-T-022 baseline (now "high-half-steady-state to
    // end", not "MMU-activation to end"). Both excluded costs are immaterial
    // against the ~ms boot-to-end total; the perf review records the shift.
    let boot_ns = cpu.now_ns();
    // SAFETY: single-core; no concurrent writer exists before `start()`.
    // Audit: UNSAFE-2026-0010.
    BOOT_NS.init(boot_ns);

    // SAFETY: The primary owns the board's GICv2 MMIO windows, now
    // available through the high device mapping. These addresses cannot
    // be checked by the type system. Audit: UNSAFE-2026-0019.
    let gic = unsafe {
        QemuVirtGic::new(
            tyrne_hal::phys_to_kernel_va(PhysAddr(QEMU_VIRT_GIC_DISTRIBUTOR_BASE)).0,
            tyrne_hal::phys_to_kernel_va(PhysAddr(QEMU_VIRT_GIC_CPU_INTERFACE_BASE)).0,
        )
    };
    let count = gic.cpu_count();
    if !start_protocol::supported(
        count,
        reset_el,
        cfg!(any(feature = "perf-bench", feature = "mmu-range-test")),
    ) {
        console.write_bytes(b"tyrne: unsupported CPU topology\n");
        startup::reject();
    }
    GIC.init(&here, gic);

    // ── PMM init — T-017 / ADR-0035 ──────────────────────────────────────────
    //
    // The high-half direct map covers the full PMM extent. The linker
    // places `__stack_top` after the loaded image, boot tables and stack.
    // Convert its high-half address to the physical end of the reserved
    // region, then round up so the final partial page stays reserved.
    let stack_top_addr =
        tyrne_hal::kernel_va_to_phys(VirtAddr(core::ptr::addr_of!(__stack_top) as usize));
    let stack_top_aligned_up = stack_top_addr.0.saturating_add(PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    let pmm_extent = PhysFrameRange::new(PhysAddr(PMM_EXTENT_START), PhysAddr(PMM_EXTENT_END));
    let pmm_reserved = [
        // (1) QEMU firmware-reserved region: PMM extent start
        // through the kernel image's load address.
        PhysFrameRange::new(PhysAddr(PMM_EXTENT_START), PhysAddr(KERNEL_IMAGE_START)),
        // (2) Kernel image (.text + .rodata + .data) + .bss
        // (which contains .boot_pt) + boot-stack region.
        PhysFrameRange::new(PhysAddr(KERNEL_IMAGE_START), PhysAddr(stack_top_aligned_up)),
    ];
    // SAFETY: the QEMU RAM extent is writable through the high-half direct
    // map. The two reservations exclude firmware and the image through the
    // boot stack. This boot path gives the remaining frames to the only PMM
    // before any runtime allocation. Bounds checks alone cannot prove this
    // RAM ownership. Audit: UNSAFE-2026-0026.
    let pmm_value = unsafe { BspPmm::new(pmm_extent, &pmm_reserved) }
        .expect("Pmm::new — BSP-static config; reservation list is well-formed by construction");
    // Verify the actual PMM exclusion, including the two shared L2s and
    // all stacks. Ownership transfers once, after exclusive scratch use.
    let tables =
        tyrne_hal::kernel_va_to_phys(VirtAddr(core::ptr::addr_of!(__boot_pt_start) as usize));
    let table_end =
        tyrne_hal::kernel_va_to_phys(VirtAddr(core::ptr::addr_of!(__boot_pt_end) as usize));
    let stacks =
        tyrne_hal::kernel_va_to_phys(VirtAddr(core::ptr::addr_of!(__secondary_stacks) as usize));
    let primary_bottom =
        tyrne_hal::kernel_va_to_phys(VirtAddr(core::ptr::addr_of!(__stack_bottom) as usize));
    assert!(
        table_end.0.checked_sub(tables.0) == Some(7 * PAGE_SIZE)
            && tables.0 >= KERNEL_IMAGE_START
            && table_end <= stacks
            && stacks.0.is_multiple_of(PAGE_SIZE)
            && primary_bottom.0.checked_sub(stacks.0) == Some(3 * startup::PEER_STACK_BYTES)
            && stack_top_addr.0.checked_sub(primary_bottom.0) == Some(65536)
            && stack_top_addr.0 <= PMM_EXTENT_END
            && !pmm_value.could_yield_pa_overlapping(tables..stack_top_addr)
    );
    #[cfg(feature = "mmu-range-test")]
    let pmm_value = {
        let mut pmm = pmm_value;
        mmu_range_test::run(&mut pmm, console);
        pmm
    };

    let pmm_stats = pmm_value.stats();
    PMM.init(IrqLock::new(pmm_value));
    {
        let mut w = FmtWriter(console);
        let _ = writeln!(
            w,
            "tyrne: pmm initialized ({} frames available; {} reserved)",
            pmm_stats.free_frames, pmm_stats.reserved_frames
        );
    }

    // ── Address-space arena init — T-018 / ADR-0028 ───────────────────────────
    //
    // Materialise the BSP-specific `Mmu` instance, then wrap the populated
    // bootstrap L0 frame after retiring its TTBR0_EL1 regime. Publish it
    // as arena slot 0 and mint its authority in BOOTSTRAP_AS_TABLE. The
    // existing-root wrapper preserves the descriptors for the retained
    // kernel-init address space.

    MMU.init(mmu::QemuVirtMmu::new());
    AS_ARENA.init(tyrne_kernel::mm::AddressSpaceArena::new());

    // Recover the retained L0 frame's physical address from its high-half
    // linker symbol. mmu_bootstrap populated this frame before switching
    // to the high-half regime.
    //
    // SAFETY: `addr_of!` of an `extern "C"` static is itself safe — no
    // load happens here, only the symbol's address is taken.
    let l0_root = {
        // `addr_of!` resolves HIGH (high-half execution); the L0 root is named
        // by its PA, so convert back (ADR-0033 §Negative — addr_of!-as-PA fix).
        let pa = tyrne_hal::kernel_va_to_phys(VirtAddr(core::ptr::addr_of!(__boot_pt_l0) as usize));
        tyrne_hal::PhysFrame::from_aligned(pa)
            .expect("L0 root must be 4 KiB-aligned per linker.ld `.boot_pt` reservation")
    };

    // Wrap the bootstrap root (the low-identity L0 `mmu_bootstrap` built)
    // and publish it as arena slot 0. The `bootstrap_root_pa` for the banner
    // is read directly from `l0_root` — the wrapped `AddressSpace<QemuVirtMmu>`
    // stores exactly this `PhysFrame` and the round-trip is pinned by
    // `wrap_bootstrap_returns_address_space_with_root` in
    // `kernel/src/mm/address_space.rs::tests`.
    let bootstrap_root_pa = l0_root.as_usize();
    // SAFETY:
    // - `QemuVirtAddressSpace::from_existing_root(l0_root)` requires
    //   `l0_root` to be a valid, **populated** VMSAv8 L0 translation table
    //   (see its `# Safety` doc). `mmu_bootstrap` populated this exact frame
    //   as the low-identity root and installed it in `TTBR0_EL1`; **post-T-022
    //   `kernel_main_high` has already freed `TTBR0_EL1` (null + `EPD0 = 1`)
    //   before this block runs**, so the frame is no longer the *live* TTBR0 —
    //   it is a populated-but-uninstalled table retained as arena slot 0
    //   (kernel-init's AS authority + the cap-derivation parent for the
    //   loader). Its descriptors are correctly encoded per the host-tested
    //   `tyrne_hal::mmu::vmsav8` encoders. The wrap does NOT zero-fill (which
    //   would corrupt the populated descriptor topology a future `activate` /
    //   `map` walk relies on) — that is why it cannot route through the
    //   zero-fill `create_address_space`. Audit: UNSAFE-2026-0028 (+ its
    //   2026-05-30 T-022 Amendment refining "live" → "populated").
    let bootstrap_as_handle = unsafe {
        let arena = &mut *AS_ARENA.borrow_mut(&here);
        let inner = mmu::QemuVirtAddressSpace::from_existing_root(l0_root);
        // Stash a copy for `syscall_entry`'s `task_as` (gate #1 translation
        // source). `QemuVirtAddressSpace` is `Copy` — the same root the kernel
        // arena's bootstrap AS wraps below. Audit: UNSAFE-2026-0010 (primary slot).
        BOOTSTRAP_AS.init(inner);
        let address_space = tyrne_kernel::mm::AddressSpace::wrap_bootstrap(inner);
        tyrne_kernel::mm::create_address_space(arena, address_space)
            .expect("bootstrap AS allocation in empty arena cannot fail")
    };

    debug_assert_eq!(
        bootstrap_as_handle,
        tyrne_kernel::mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE,
        "bootstrap AS allocation invariant violated: first_slot() assumption broken"
    );

    // Mint the bootstrap AS authority cap. The kernel-init holds full
    // rights over the bootstrap AS; future per-AS caps land via
    // cap_create_address_space with narrowed rights.
    //
    BOOTSTRAP_AS_TABLE.init(CapabilityTable::new());
    FAILCLOSED_TABLE.init(tyrne_kernel::syscall::FailClosedTable::default());
    let bootstrap_as_cap = {
        let table = &mut *BOOTSTRAP_AS_TABLE.borrow_mut(&here);
        let cap = Capability::new(
            CapRights::DUPLICATE | CapRights::DERIVE | CapRights::REVOKE | CapRights::TRANSFER,
            CapObject::AddressSpace(bootstrap_as_handle),
        );
        table
            .insert_root(cap)
            .expect("bootstrap AS cap mint in empty table cannot fail")
    };
    // SAFETY: BOOTSTRAP_AS_CAP write installs the just-minted handle.
    // Audit: UNSAFE-2026-0010.
    BOOTSTRAP_AS_CAP.init(bootstrap_as_cap);

    {
        let mut w = FmtWriter(console);
        let _ = writeln!(
            w,
            "tyrne: address-space-arena ready (1 / {} slots used; bootstrap AS root = {:#x})",
            tyrne_kernel::mm::ADDRESS_SPACE_ARENA_CAPACITY,
            bootstrap_root_pa
        );
    }

    // Both cooperative profiles enter EL0. Run images set and verify
    // the same policy on each CPU during run::protect.
    #[cfg(not(any(feature = "irq-check", feature = "preempt")))]
    assert!(cpu::restrict_counters(), "EL0 counter policy failed");

    // ── Workload select (T-029): cooperative demo, OR the perf micro-bench ────
    // With `perf-bench` (off by default) this is a MEASUREMENT BUILD — it runs
    // the context-switch + IPC micro-benches and parks; the entire cooperative
    // demo + EL0 task below is compiled out (the `#[cfg(not(...))]` block), so
    // the production kernel (feature off) is byte-identical to before T-029.
    #[cfg(feature = "perf-bench")]
    perf_bench::run(cpu, console, bootstrap_as_handle, count);

    #[cfg(not(feature = "perf-bench"))]
    {
        // ── Task loader smoke — T-019 / ADR-0029 ──────────────────────────────
        //
        // First runtime exerciser of the loader half of B4: load the
        // embedded raw-flat userspace placeholder blob into a fresh
        // address space and print a one-line metadata banner. **Does NOT
        // execute the loaded image** — runnability gates on B5/B6 per
        // phase-b §B4 §Revision-notes. This block is the first post-
        // bootstrap caller of `cap_create_address_space` + `cap_map`, so
        // it exercises UNSAFE-2026-0025 (page-table descriptor writes)
        // and UNSAFE-2026-0026 (PMM frame zero-fill) for real, and is
        // the introducing site for UNSAFE-2026-0027 (the loader's
        // copy_nonoverlapping byte-copy).
        //
        let loaded = {
            let mmu = MMU.get(&here);
            let table = &mut *BOOTSTRAP_AS_TABLE.borrow_mut(&here);
            let arena = &mut *AS_ARENA.borrow_mut(&here);
            let parent_cap = *BOOTSTRAP_AS_CAP.get(&here);
            // `new_rights = CapRights::empty()` is intentional in v1: the
            // address-space cap-rights model is **kind-only** today, not
            // per-operation. `resolve_address_space_cap`'s doc-comment
            // (`kernel/src/mm/address_space.rs`) records the v1 contract
            // — "this helper checks the cap *kind* only — not the specific
            // rights bits; per-operation rights (`MAP`, `UNMAP`, `ACTIVATE`)
            // are deferred to B5+ and will require an ADR". The
            // `CapRights` enum (`kernel/src/cap/rights.rs`) accordingly
            // exposes `DUPLICATE / DERIVE / REVOKE / TRANSFER / SEND / RECV /
            // NOTIFY` only — no `MAP` / `UNMAP` bit exists to pass here.
            // When the future ADR introduces them, this call site updates
            // to `CapRights::MAP | CapRights::UNMAP` (the minimum set the
            // loader exercises on the new cap: `cap_map` for installs +
            // `cap_unmap` for rollback); the change is purely additive at
            // this site.
            PMM.get(&here)
                .try_with(cpu, |pmm| {
                    load_image(
                        // The IRQ checker can substitute one instruction
                        // in a private ELF. Keep the loader read observable
                        // in optimized builds, too.
                        #[cfg(any(feature = "irq-check", feature = "preempt"))]
                        core::hint::black_box(USERSPACE_IMAGE),
                        #[cfg(not(any(feature = "irq-check", feature = "preempt")))]
                        &USERSPACE_IMAGE,
                        pmm,
                        mmu,
                        table,
                        arena,
                        parent_cap,
                        CapRights::empty(),
                        VirtAddr(USERSPACE_IMAGE_BASE_VA),
                        USERSPACE_STACK_PAGES,
                    )
                })
                .expect("PMM busy during exclusive boot")
                .expect("task_loader::load_image failed on BSP smoke")
        };

        // `loaded` is consumed by the EL0 task wire-up below (T-028): it is turned
        // into a runnable Task (`task_create_from_image`) + scheduled
        // (`add_user_task`) after `TASK_ARENA` is published. (B4/B5 only printed +
        // discarded it; B6 runs it.)

        // Program the controller now. IRQ admission follows object setup.
        // SAFETY: GIC was published before PMM initialization. CPU 0 alone
        // initializes the distributor, then its local bank. DAIF is masked so no
        // IRQ can fire mid-init. Audit: UNSAFE-2026-0019.
        let target = unsafe {
            let gic_ref = GIC.get(&here);
            gic_ref.init_distributor();
            gic_ref.init_local()
        }
        .unwrap_or_else(|| startup::abort_primary(console));

        // ── Timer banner — T-009 (now post-MMU) ──────────────────────────────────
        //
        // The CPU's Timer impl is live the moment `QemuVirtCpu::new` returned
        // (it sampled CNTFRQ_EL0 and cached the resolution). Print the timer
        // parameters so QEMU output makes the measurement visible. The UART
        // write goes through the device-nGnRnE mapping installed by
        // `mmu_bootstrap`. The boot-to-end baseline (`BOOT_NS`) was captured just
        // above — *post* high-half migration — so it measures the high-half steady
        // state and therefore *excludes* the MMU-activation + migration cost (see
        // the `boot_ns` snapshot comment above for the metric-meaning shift vs the
        // pre-T-022 baseline, which included MMU activation).
        {
            let mut w = FmtWriter(console);
            let _ = writeln!(
                w,
                "tyrne: timer ready ({} Hz, resolution {} ns)",
                cpu.frequency_hz(),
                cpu.resolution_ns()
            );
        }

        // ── Kernel-object setup ───────────────────────────────────────────────────

        // The arena borrow ends before scheduler publication.
        // SAFETY: single-core; no task is running yet. Audit: UNSAFE-2026-0010.
        TASK_ARENA.init(TaskArena::default());
        #[cfg(feature = "preempt")]
        run::boot(count, target, &loaded);
        // SAFETY: `TASK_ARENA` was just written above; momentary `&mut` is
        // scoped to these three `create_task` calls and drops before any task
        // runs. Audit: UNSAFE-2026-0014.
        let (handle_a, handle_b, handle_idle, user_task_handle, user_as_handle) = {
            let arena = &mut *TASK_ARENA.borrow_mut(&here);
            let ha = create_task(arena, Task::new(0, bootstrap_as_handle))
                .expect("create_task A failed");
            let hb = create_task(arena, Task::new(1, bootstrap_as_handle))
                .expect("create_task B failed");
            let hi = create_task(arena, Task::new(2, bootstrap_as_handle))
                .expect("create_task idle failed");

            // ── First EL0 userspace task (T-028) ──────────────────────────────
            // Turn the `loaded` `hello` image (from `load_image` above) into a
            // runnable Task: resolve its fresh AS cap, mint the Task via the T-024
            // `task_create_from_image` bridge (create_task + a root Task cap), then
            // resolve that Task cap back to the `TaskHandle` `add_user_task` needs.
            // The AS + Task caps live in `BOOTSTRAP_AS_TABLE` (kernel-side object
            // management). The scheduler block below publishes the EL0 task's own
            // table, optionally seeded by the debug-console feature.
            //
            // SAFETY: `BOOTSTRAP_AS_TABLE` was written in the bootstrap-AS block
            // far above; v1 is single-core + the scheduler is not yet started, so
            // this momentary `&mut` is unaliased and drops at this block's end (no
            // cross-switch). Audit: UNSAFE-2026-0010 + UNSAFE-2026-0014.
            let bootstrap_table = &mut *BOOTSTRAP_AS_TABLE.borrow_mut(&here);
            let user_as_handle = {
                let cap = bootstrap_table
                    .lookup(loaded.as_cap)
                    .expect("EL0 task: loaded AS cap is stale");
                match cap.object() {
                    CapObject::AddressSpace(h) => h,
                    _ => panic!("EL0 task: loaded.as_cap is not an AddressSpace cap"),
                }
            };
            let task_cap = task_create_from_image(
                &loaded,
                bootstrap_table,
                arena,
                3,
                CapRights::DUPLICATE | CapRights::DERIVE | CapRights::REVOKE,
            )
            .expect("EL0 task: task_create_from_image failed");
            let user_task_handle = {
                let cap = bootstrap_table
                    .lookup(task_cap)
                    .expect("EL0 task: minted Task cap is stale");
                match cap.object() {
                    CapObject::Task(h) => h,
                    _ => panic!("EL0 task: task_create_from_image returned a non-Task cap"),
                }
            };

            (ha, hb, hi, user_task_handle, user_as_handle)
        };

        // ── IPC infrastructure ────────────────────────────────────────────────────

        let mut ep_arena = EndpointArena::default();
        let ep_handle =
            create_endpoint(&mut ep_arena, Endpoint::new(0)).expect("create_endpoint failed");

        // Least privilege: both tasks need both directions on the same endpoint —
        // A sends the initial message and receives the reply; B receives the
        // initial message and sends the reply. Neither task duplicates or
        // transfers the endpoint capability (every `ipc_*` call passes `None`),
        // so DUPLICATE and TRANSFER rights are deliberately omitted.
        let ep_rights = CapRights::SEND | CapRights::RECV;

        let mut table_a = CapabilityTable::new();
        let mut table_b = CapabilityTable::new();

        let cap_a = Capability::new(ep_rights, CapObject::Endpoint(ep_handle));
        let cap_b = Capability::new(ep_rights, CapObject::Endpoint(ep_handle));

        let ep_cap_a = table_a
            .insert_root(cap_a)
            .expect("table A: insert_root failed");
        let ep_cap_b = table_b
            .insert_root(cap_b)
            .expect("table B: insert_root failed");

        // Hello has a dedicated table in every build. The diagnostic build
        // also gives it the least-privilege console capability at the ABI
        // handle `tyrne_user::HELLO_CONSOLE_CAP`.
        let user_task_table = CapabilityTable::new();
        #[cfg(all(
            feature = "debug-console",
            not(any(feature = "irq-check", feature = "preempt"))
        ))]
        let user_task_table = {
            let mut table = user_task_table;
            let console_cap = table
                .insert_root(Capability::new(
                    CapRights::CONSOLE_WRITE,
                    CapObject::DebugConsole,
                ))
                .expect("EL0 task: console cap insert_root failed");
            assert!(
                console_cap.index() == 0 && console_cap.generation() == 0,
                "EL0 task: DebugConsole cap must resolve to HELLO_CONSOLE_CAP (index 0, generation 0)"
            );
            table
        };

        // Publish IPC state before the scheduler starts.
        // SAFETY: single-core; no task is running yet. Audit: UNSAFE-2026-0010.
        EP_ARENA.init(ep_arena);
        IPC_QUEUES.init(IpcQueues::new());
        TABLE_A.init(table_a);
        TABLE_B.init(table_b);
        EP_CAP_A.init(ep_cap_a);
        EP_CAP_B.init(ep_cap_b);
        // The EL0 task's own table — published before `add_user_task` records
        // its `*mut` (gate #3) and before `start()`.
        preflight_user(&here, user_task_handle, user_as_handle);
        USER_TASK_TABLE.init(user_task_table);

        // ── Scheduler setup ───────────────────────────────────────────────────────

        let mut sched = Scheduler::<QemuVirtCpu>::new();

        // Task B is added FIRST so the scheduler runs B before A. B calls
        // ipc_recv_and_yield and enters RecvWaiting; only then does A call
        // ipc_send_and_yield, ensuring Delivered (not Enqueued) on the first send.
        // The idle task is registered via `register_idle` (NOT `add_task`) per
        // [ADR-0026]: idle lives in the dispatcher's fallback slot
        // (`Scheduler::idle`) and is dispatched only when the ready queue is
        // empty. This is the structural fix for the 2026-05-06 smoke regression
        // — idle is no longer a FIFO resident that round-robin can dispatch
        // ahead of a just-unblocked receiver.
        //
        // SAFETY: add_task / register_idle call init_context; stack tops are
        // 16-byte aligned (guaranteed by TaskStack's repr) and remain valid
        // for the process lifetime. Entry functions are `fn() -> !`. Audit:
        // UNSAFE-2026-0009 (init_context site) + UNSAFE-2026-0014
        // (register_idle's momentary `&mut Scheduler<C>` discipline).
        //
        // [ADR-0026]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0026-idle-dispatch-fallback.md
        unsafe {
            sched
                .add_task(
                    cpu,
                    handle_b,
                    bootstrap_as_handle,
                    task_b,
                    TASK_B_STACK.top(),
                )
                .expect("add_task B failed: queue full or arena exhausted");
            sched
                .add_task(
                    cpu,
                    handle_a,
                    bootstrap_as_handle,
                    task_a,
                    TASK_A_STACK.top(),
                )
                .expect("add_task A failed: queue full or arena exhausted");
            // The first EL0 userspace task (T-028): enqueued Ready after the kernel
            // demo tasks. On dispatch the scheduler activates its address space
            // (installs the per-task `TTBR0_EL1` + clears `EPD0` — `QemuVirtMmu::
            // activate`), then `enter_el0` `ERET`s into EL0 at the image entry; its
            // `console_write` / `task_exit` SVCs take the lower-EL `+0x400` vector.
            // Gate #3: `USER_TASK_TABLE` (the task's OWN caps) is recorded here so
            // `syscall_entry` resolves the `console_write` cap against it.
            //
            // SAFETY: `init_user_context` (via `add_user_task`) seeds the `enter_el0`
            // trampoline; `user_sp` (loader page-aligned stack top) + `kernel_stack_top`
            // (`TaskStack` repr) are 16-byte aligned + non-null (`add_user_task`
            // checks both before registration); `USER_TASK_TABLE` is published above + lives for
            // the program, and the recorded `*mut CapabilityTable` follows the
            // [ADR-0021] no-`&mut`-across-switch discipline. Audit: UNSAFE-2026-0014
            // (the cap-table-pointer record) + UNSAFE-2026-0032 (`enter_el0`) +
            // UNSAFE-2026-0030 (the gate-#1 copy-user this enables).
            sched
                .add_user_task(
                    cpu,
                    user_task_handle,
                    user_as_handle,
                    loaded.entry_va.0,
                    loaded.stack_top_va.0,
                    USER_TASK_STACK.top(),
                    USER_TASK_TABLE.as_mut_ptr(&here),
                )
                .expect("add_user_task (EL0 hello) failed: queue full or arena exhausted");
            register_idle(
                core::ptr::from_mut(&mut sched),
                cpu,
                handle_idle,
                bootstrap_as_handle,
                idle_entry,
                TASK_IDLE_STACK.top(),
            );
        }

        // Publish the scheduler before transferring control.
        // SAFETY: single-core; no task is running yet. Audit: UNSAFE-2026-0010.
        SCHED.init(&here, core::cell::RefCell::new(sched));
        mmu::seal();
        #[cfg(feature = "mmu-range-test")]
        {
            let arena = AS_ARENA.borrow(&here);
            let space = tyrne_kernel::mm::get_address_space(&arena, user_as_handle)
                .expect("sealed user registration");
            mmu::check_seal(*space.inner(), loaded.entry_va);
            console.write_bytes(b"tyrne: mapping seal passed\n");
        }

        // The B5 `+0x200` EL1-stub fail-closed smoke (T-026) is **retired** here:
        // a real EL0 task (`add_user_task` above) now exercises the syscall boundary
        // for real via the lower-EL `+0x400` vector (the live round-trip below). The
        // no-current-task fail-closed property the stub demonstrated is covered by
        // the host dispatcher tests (`*_with_no_current_task_fails_closed`).

        startup::launch(count, cpu.frequency_hz(), target, console);
        #[cfg(feature = "irq-check")]
        run::launch(count, user_as_handle, loaded.entry_va, loaded.stack_top_va);
        // ADR-0055 keeps ordinary EL1 and EL0 masked through idle.
        console.write_bytes(b"tyrne: starting cooperative scheduler\n");

        // Transfer control to Task B (the first ready task). Does not return.
        // SAFETY: per ADR-0021 — `SCHED.as_mut_ptr()` is a checked raw access
        // (UNSAFE-2026-0013); `SCHED` was written above and no other code path
        // holds a `&mut Scheduler` at this point. `start` honours the raw-pointer
        // discipline: no `&mut` is live across the initial context switch.
        // Audit: UNSAFE-2026-0014.
        //
        // No defensive `loop {}` follows: `start` is `-> !`, so the type
        // system proves nothing after this call is reachable. Adding a
        // belt-and-braces parking loop would be flagged as
        // `unreachable_code` — for the `-> !` case the type signature is
        // already the belt-and-braces (any future refactor that drops
        // `-> !` becomes a hard build error in every caller's return-type
        // analysis).
        unsafe {
            start(SCHED.as_mut_ptr(&here), cpu, activation(&here));
        }
    }
}

// ─── Panic handler ────────────────────────────────────────────────────────────

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    #[cfg(any(feature = "irq-check", feature = "preempt"))]
    if run::started() {
        run::panic_stop();
    }
    #[cfg(any(feature = "irq-check", feature = "preempt"))]
    if startup::admitted() {
        run::abort_startup();
    }
    boot_panic(info)
}

// Separate the boot-only diagnostic chain from the post-release panic
// path. All run stacks are installed after the irreversible release.
#[inline(never)]
fn boot_panic(info: &PanicInfo) -> ! {
    cpu::mask_fatal();
    primary::require_primary();
    // Pick the UART MMIO alias for the regime we panicked in, so the panic
    // prints in BOTH the early-boot (pre-migration, low identity) and the
    // steady-state (post-migration, high half) windows — rather than silently
    // translation-faulting if the high alias is used before it is live. The
    // migration trampoline rebases `SP` into the high half, so
    // `sp >= KERNEL_HIGH_HALF_OFFSET` iff the kernel is running high (where the
    // low identity is gone and the high device alias is the only mapped UART);
    // below it we are still on the low identity stack and the physical base is
    // mapped.
    let sp: usize;
    // SAFETY: reading `SP` into a GPR is a side-effect-free register move; no
    // memory/stack/flags touched. Audit: UNSAFE-2026-0002.
    unsafe {
        core::arch::asm!("mov {}, sp", out(reg) sp, options(nostack, nomem, preserves_flags));
    }
    let uart_base = if sp >= KERNEL_HIGH_HALF_OFFSET {
        tyrne_hal::phys_to_kernel_va(PhysAddr(PL011_UART_BASE)).0
    } else {
        PL011_UART_BASE
    };
    // SAFETY: constructing a fresh Pl011Uart in the panic path is best-effort
    // diagnostic output. Writes may interleave if the original instance is
    // still reachable — acceptable per the Console contract (ADR-0007). The
    // base is the regime-correct alias selected above. Audit: UNSAFE-2026-0002.
    let console = unsafe { Pl011Uart::new(uart_base) };

    console.write_bytes(b"\n!! tyrne panic !!\n");
    let mut w = FmtWriter(&console);
    let _ = writeln!(w, "{info}");

    startup::reject()
}
