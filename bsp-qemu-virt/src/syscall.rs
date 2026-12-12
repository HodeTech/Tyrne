//! BSP-side syscall glue: the `SVC` trap frame and the Rust entry the
//! `vectors.s` sync trampoline calls.
//!
//! The architecture-agnostic, panic-free dispatch logic lives in the kernel
//! ([`tyrne_kernel::syscall`]). This module owns only the **hardware-facing**
//! half:
//!
//! - [`SyscallTrapFrame`] — the `#[repr(C)]` mirror of the register frame the
//!   `tyrne_sync_trampoline` in `vectors.s` saves (`x0`–`x30` + `SP_EL0` +
//!   `ELR_EL1` + `SPSR_EL1`); its field order and offsets must match the asm
//!   `stp` sequence byte-for-byte. Compile-time checks pin size, alignment and offsets.
//! - [`syscall_entry`] — reads the syscall number + arguments from the saved
//!   frame, builds a [`SyscallContext`] from the BSP statics, calls
//!   [`tyrne_kernel::syscall::dispatch()`], and applies the returned
//!   [`SyscallEffect`] by writing the status + payload back into the frame.
//!
//! ## The `0x200` / `0x400` split
//!
//! Only lower-EL `AArch64` sync at `+0x400` can dispatch SVC #0.
//! Current-EL sync at `+0x200` is terminal under ADR-0055.
//!
//! The scheduler supplies the running task's capability table, access window
//! and resolved live address space. An invalid execution
//! identity or root stops before dispatch. Only a verified task lacking
//! authority uses the empty [fallback table][crate::FAILCLOSED_TABLE].
//! The task-control operations return `NoCurrentTask` in that case.
//!
//! Audit: UNSAFE-2026-0029 (the trap-frame asm + this entry's frame
//! reads/writes).
//!
//! [adr-0030]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0030-syscall-abi.md

use tyrne_hal::Console; // `write_bytes` (the task-exit termination report)
use tyrne_kernel::syscall::{
    dispatch, select_task_bindings, SyscallArgs, SyscallCaller, SyscallContext, SyscallEffect,
};

/// Saved-register frame the `tyrne_sync_trampoline` in `vectors.s` populates
/// before branching into [`syscall_entry`] on an `SVC`.
///
/// `#[repr(C)]` is **mandatory**: the field order and byte offsets must match
/// the asm `stp` sequence in `vectors.s` exactly. The frame is 272 bytes total
/// (`x0`–`x29` as 15 pairs, then `x30`/`SP_EL0`, then `ELR_EL1`/`SPSR_EL1`),
/// 16-byte SP-aligned. The cooperative trampoline preserves FP/SIMD in
/// a separate 528-byte spill (ADR-0048). The independent asynchronous
/// run vectors use a complete 832-byte frame (ADR-0052).
///
/// Fields are private: the only reader/writer is [`syscall_entry`] in this
/// module, and keeping the raw register snapshot un-`pub` avoids exposing
/// (or accidentally logging) trapped register contents elsewhere.
#[repr(C)]
pub struct SyscallTrapFrame {
    // `x0`–`x29` saved as 15 consecutive pairs at offsets 0x00..0xF0.
    x0_x1: [u64; 2],
    x2_x3: [u64; 2],
    x4_x5: [u64; 2],
    x6_x7: [u64; 2],
    x8_x9: [u64; 2],
    x10_x11: [u64; 2],
    x12_x13: [u64; 2],
    x14_x15: [u64; 2],
    x16_x17: [u64; 2],
    x18_x19: [u64; 2],
    x20_x21: [u64; 2],
    x22_x23: [u64; 2],
    x24_x25: [u64; 2],
    x26_x27: [u64; 2],
    x28_x29: [u64; 2],
    /// `x30` (LR) at 0xF0 and `SP_EL0` at 0xF8.
    x30_sp_el0: [u64; 2],
    /// `ELR_EL1` (return address) at 0x100 and `SPSR_EL1` (saved PSTATE) at 0x108.
    elr_spsr: [u64; 2],
}

// The layout table in vectors.s supplies these offsets. The trampoline
// preserves 16-byte stack alignment when it reserves the frame.
const _: () = assert!(core::mem::size_of::<SyscallTrapFrame>() == 272);
const _: () = assert!(16_usize.is_multiple_of(core::mem::align_of::<SyscallTrapFrame>()));
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x0_x1) == 0x00);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x2_x3) == 0x10);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x4_x5) == 0x20);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x6_x7) == 0x30);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x8_x9) == 0x40);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x10_x11) == 0x50);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x12_x13) == 0x60);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x14_x15) == 0x70);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x16_x17) == 0x80);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x18_x19) == 0x90);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x20_x21) == 0xA0);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x22_x23) == 0xB0);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x24_x25) == 0xC0);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x26_x27) == 0xD0);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x28_x29) == 0xE0);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, x30_sp_el0) == 0xF0);
const _: () = assert!(core::mem::offset_of!(SyscallTrapFrame, elr_spsr) == 0x100);

// The B5 whole-RAM-extent `SYSCALL_USER_WINDOW_LEN` is gone: post-gate-#3
// (T-026) the user-access window is **per task**, sourced from the scheduler's
// current task (`current_user_window()`), not a fixed extent — see `syscall_entry`.

// A private, payload-free postmortem word. Only the cooperative primary
// can store here and the rejecting path never returns to dispatch.
// SAFETY: The unique TYRNE_SVC_REJECTION export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0029.
#[unsafe(no_mangle)]
static TYRNE_SVC_REJECTION: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

#[repr(u32)]
enum Rejection {
    Execution = 1,
    Registration,
    Root,
    Table,
    Resumption,
}

fn reject(reason: Rejection) -> ! {
    TYRNE_SVC_REJECTION.store(reason as u32, core::sync::atomic::Ordering::Release);
    crate::startup::reject()
}

type Execution = (
    tyrne_kernel::obj::TaskHandle,
    tyrne_kernel::mm::AddressSpaceHandle,
    usize,
);

/// Complete all kernel borrows before applying a scheduling directive.
fn dispatch_current(
    args: SyscallArgs,
    here: &crate::primary::Access,
) -> (SyscallEffect, Execution) {
    #[cfg(feature = "perf-bench")]
    let bench_is_bound;

    // Keep all registration and backing owners pinned through dispatch.
    // Recorded table addresses are identities only (ADR-0051). Never
    // dereference one. All guards end before any context handoff.
    let expected;
    let effect = {
        let sched = crate::SCHED.borrow(here);
        let tasks = crate::TASK_ARENA.borrow(here);
        let arena = crate::AS_ARENA.borrow(here);
        let Some((task, handle)) = sched.execution(&tasks) else {
            reject(Rejection::Execution)
        };
        let Some(space) = tyrne_kernel::mm::get_address_space(&arena, handle) else {
            reject(Rejection::Registration)
        };
        let space = space.inner();
        let root = space.root().as_usize();
        if handle == tyrne_kernel::mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE
            || !crate::mmu::installed(root)
        {
            reject(Rejection::Root);
        }
        expected = (task, handle, root);
        let selected = select_task_bindings(
            sched.current_user_table(),
            sched.current_user_window(),
            Some(space),
        );
        #[cfg(feature = "perf-bench")]
        {
            bench_is_bound = selected.is_some();
        }
        let mut fallback;
        let mut table;
        let caller = if let Some((identity, window, space)) = selected {
            table = crate::USER_TASK_TABLE
                .claim(here, identity)
                .unwrap_or_else(|| reject(Rejection::Table));
            // SAFETY: The live Task and root match the registration. Its
            // private loaded leaves are disjoint from kernel storage and
            // retained under the global edit seal. The checked table and
            // arena borrows last through dispatch. Safe Rust cannot prove
            // ownership of a user VA. Audit: UNSAFE-2026-0030.
            unsafe { SyscallCaller::bound(&mut table, window, space) }
        } else {
            fallback = crate::FAILCLOSED_TABLE.borrow_mut(here);
            SyscallCaller::fail_closed(&mut fallback, crate::BOOTSTRAP_AS.get(here))
        };
        let mut ctx = SyscallContext {
            ep_arena: &mut crate::EP_ARENA.borrow_mut(here),
            queues: &mut crate::IPC_QUEUES.borrow_mut(here),
            caller,
            console: crate::CONSOLE.get(here),
            mmu: crate::MMU.get(here),
        };
        dispatch(&mut ctx, args)
    };

    // T-029 Phase 2 (perf-bench measurement build only): time consecutive EL0
    // syscall round-trips kernel-side and, after N, force `Terminate` to end the
    // bench EL0 task (handing off to the ctx/IPC benches). Feature-gated, so
    // production `syscall_entry` is byte-identical. See `perf_bench`.
    #[cfg(feature = "perf-bench")]
    let effect = crate::perf_bench::el0_roundtrip_tick(effect, bench_is_bound, here);

    (effect, expected)
}

/// Rust entry for the `SVC` sync trampoline (`vectors.s`).
///
/// Reads the syscall number (`x8`) and arguments (`x0`–`x5`) from the saved
/// `frame`, dispatches through [`tyrne_kernel::syscall::dispatch()`], and applies
/// the resulting [`SyscallEffect`] by writing the status (`x0`) and payload
/// (`x1`–`x7`) back into the frame. Returns to the trampoline, which restores
/// the (now result-bearing) frame and `ERET`s.
///
/// # Safety
///
/// `extern "C"` so the asm trampoline can `bl` it. `frame` is guaranteed valid
/// by the trampoline (constructed via `stp` immediately before the `bl`, on the
/// kernel stack); this function dereferences it only inside `unsafe` blocks.
///
/// **Why `unsafe` is required.** The function reads and writes the saved
/// register frame through a raw `*mut SyscallTrapFrame` (the asm calling
/// convention passes a pointer, not a `&mut`), and it materialises momentary
/// references to the write-once BSP statics through checked accessors.
/// **Invariants upheld.** (1) The statics it reaches (`SCHED` / `EP_ARENA` /
/// `IPC_QUEUES` / `CONSOLE` / `MMU` / `AS_ARENA` / `FAILCLOSED_TABLE` /
/// `BOOTSTRAP_AS`) are initialized before any task dispatch in both ordinary
/// and benchmark boot. (2) only CPU 0 can dispatch and the
/// `SVC` handler runs with interrupts masked (exception entry masks `DAIF`), so
/// no peer aliases them mid-call; (3) the momentary `&mut`s are scoped to the
/// single `dispatch` call and do not cross a context switch — the data-plane
/// syscalls do not switch and the control-plane ones return a directive *before*
/// any switch, honouring the [ADR-0021] discipline; (4) the frame writes touch
/// only `x0`–`x7`, leaving the trampoline's restore of `x8`–`x30` + `SP_EL0` +
/// `ELR_EL1` + `SPSR_EL1` intact; (5) **gate #3 (M4):** with a current EL0 task,
/// the identity must match the owner of a checked table borrow. The
/// empty fallback is confined to a verified root without authority.
/// Retired, unresolved or mismatched contexts stop before dispatch or
/// return. All registration and table guards drop before a switch.
/// **Rejected alternatives.** Passing a `&mut
/// SyscallTrapFrame` from the asm is impossible (asm has no Rust references);
/// holding the BSP statics behind a lock would deadlock the interrupts-masked
/// handler with no soundness gain under primary-only cooperative scheduling.
///
/// Audit: UNSAFE-2026-0029 (trap-frame asm + frame access) + UNSAFE-2026-0010
/// (`primary slot` pattern) + UNSAFE-2026-0014 (momentary `&mut` to kernel state,
/// including checked table access).
// SAFETY: The sole lower-EL vector passes the current cooperative task's
// saved frame. No safe call can supply this stack ownership or suspend
// the register context across a switch. Audit: UNSAFE-2026-0029.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syscall_entry(frame: *mut SyscallTrapFrame) {
    let here = crate::primary::require_primary();
    // The trampoline reserves the register frame first. Its FP spill lies
    // below it. Only one cooperative EL0 stack exists, retained through exit.
    let top = crate::USER_TASK_STACK.0.get().addr() + core::mem::size_of::<crate::TaskStack>();
    if frame
        .addr()
        .checked_add(core::mem::size_of::<SyscallTrapFrame>())
        != Some(top)
    {
        reject(Rejection::Execution);
    }
    // SAFETY: `frame` is valid per the trampoline contract above; read the
    // syscall number (x8) and argument words (x0..x5) out of the saved frame.
    // Audit: UNSAFE-2026-0029.
    let args = unsafe {
        let f = &*frame;
        SyscallArgs {
            number: f.x8_x9[0],
            args: [
                f.x0_x1[0], f.x0_x1[1], f.x2_x3[0], f.x2_x3[1], f.x4_x5[0], f.x4_x5[1],
            ],
        }
    };

    let (effect, expected) = dispatch_current(args, &here);
    match effect {
        SyscallEffect::Resume(r) => {
            // SAFETY: write the status (x0) + payload (x1..x7) back into the
            // saved frame; the trampoline restores them on `ERET`. Touches only
            // x0..x7. Audit: UNSAFE-2026-0029.
            unsafe {
                let f = &mut *frame;
                f.x0_x1[0] = r.status; // x0 = status
                f.x0_x1[1] = r.payload[0]; // x1
                f.x2_x3[0] = r.payload[1]; // x2
                f.x2_x3[1] = r.payload[2]; // x3
                f.x4_x5[0] = r.payload[3]; // x4
                f.x4_x5[1] = r.payload[4]; // x5
                f.x6_x7[0] = r.payload[5]; // x6
                f.x6_x7[1] = r.payload[6]; // x7
            }
        }
        SyscallEffect::Reschedule => {
            // task_yield (T-028): cooperatively yield the CPU. `yield_now`
            // re-enqueues the current EL0 task `Ready` + switches to the next;
            // when this task is re-dispatched `yield_now` returns here and we
            // `ERET` back to EL0 with `x0 = Ok` (task_yield "always succeeds in
            // v1" — ADR-0031). Reached only with a current task (the dispatcher
            // returns `Resume(NoCurrentTask)` when none — handled above).
            // NOTE: `hello` does not call task_yield, so this BSP path is wired
            // and exercised by the private yield fixture. `yield_now`'s logic
            // is host-tested, and `enter_el0` is one-shot so later resumes take
            // this cooperative path (UNSAFE-2026-0032).
            //
            // SAFETY: `SCHED` + `CPU` are published before `start()`; the SVC
            // handler runs on CPU 0 with IRQs masked (exception entry), so no
            // peer aliases them. `yield_now` honours the [ADR-0021] no-`&mut`-
            // across-switch discipline and resumes this frame on re-dispatch.
            // Audit: UNSAFE-2026-0008 + UNSAFE-2026-0014 + UNSAFE-2026-0029.
            unsafe {
                let cpu = crate::CPU.get(&here);
                let res = tyrne_kernel::sched::yield_now(
                    crate::SCHED.as_mut_ptr(&here),
                    cpu,
                    crate::activation(&here),
                );
                // `yield_now`'s only `Err` is `NoCurrentTask`, which gate #3
                // precludes here (this arm is reached only with a current task).
                // Stop on an unexpected result or stale resumption instead of
                // being masked by the `OK_STATUS` below. task_yield "always
                // succeeds in v1" (ADR-0031), so EL0 still resumes Ok.
                if res.is_err()
                    || crate::SCHED
                        .borrow(&here)
                        .execution(&crate::TASK_ARENA.borrow(&here))
                        != Some((expected.0, expected.1))
                {
                    reject(Rejection::Resumption);
                }
                (*frame).x0_x1[0] = tyrne_kernel::syscall::OK_STATUS;
            }
        }
        SyscallEffect::Terminate(_code) => {
            // task_exit (T-028): terminate the current EL0 task + dispatch the
            // next. `task_exit_current` is `-> !`: it switches to the next ready
            // task (or idle) and **abandons this syscall-handler frame**, so we
            // never `ERET` back to the exiting task (honouring the ABI's "does
            // not return"). The exiting task's slot / AS / cap table are not
            // reclaimed in v1 (the deferred SEC-T024-01 object-lifecycle gap).
            // Reached only with a current task (gate #3 rejects it otherwise).
            // The exit code is unused in v1 (the scheduler tracks no exit status).
            //
            // SAFETY: `SCHED` + `CPU` + `CONSOLE` are published before `start()`;
            // primary-only + IRQs masked in the SVC handler; `task_exit_current`
            // honours the [ADR-0021] discipline and abandons this frame (its
            // throwaway context is never restored). Audit: UNSAFE-2026-0008 +
            // UNSAFE-2026-0014 + UNSAFE-2026-0029.
            unsafe {
                let console = crate::CONSOLE.get(&here);
                console.write_bytes(b"tyrne: userspace task exited\n");
                let cpu = crate::CPU.get(&here);
                tyrne_kernel::sched::task_exit_current(
                    crate::SCHED.as_mut_ptr(&here),
                    cpu,
                    crate::activation(&here),
                );
            }
        }
    }
    // A yield may have replaced TTBR0 while this SVC was suspended.
    if !crate::mmu::installed(expected.2) {
        reject(Rejection::Root);
    }
}
