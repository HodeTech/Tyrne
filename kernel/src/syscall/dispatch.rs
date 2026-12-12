//! The panic-free syscall dispatcher.
//!
//! [`dispatch`] decodes the `x8` syscall number, validates the caller's
//! capabilities, performs the operation through an existing kernel primitive,
//! and produces a [`SyscallEffect`] for the BSP trampoline to apply. It is the
//! single most security-sensitive control-flow join in the kernel, so it is
//! held to one hard rule from [ADR-0030][adr-0030] / B0's hardening pattern:
//!
//! > **No path may `panic!` / `unwrap` / `expect` on any register-supplied
//! > input.** Every failure — bad number, missing/stale/wrong-kind capability,
//! > out-of-bounds pointer — returns a typed [`SyscallError`] as a value.
//!
//! The dispatcher operates on the **data plane** (capabilities, IPC, console,
//! user memory) and is pure, host-testable Rust over kernel state references.
//! The two **control-plane** syscalls (`task_yield` / `task_exit`) return a
//! [`SyscallEffect`] directive instead of touching the scheduler directly,
//! because the scheduler is raw-pointer-wired per [ADR-0021][adr-0021] and
//! generic over the BSP CPU — keeping them as directives keeps `dispatch`
//! testable without a live scheduler and matches [ADR-0031][adr-0031]'s "B5
//! lands the dispatch; real EL0 yield/termination is B6" split.
//!
//! Every object-naming syscall performs a capability check before any effect
//! ([P1 / P4][principles]): `send` / `recv` validate the endpoint capability
//! inside [`ipc_send`] / [`ipc_recv`]; `console_write` validates a debug-console
//! capability here before a single byte is emitted. `task_yield` / `task_exit`
//! act only on the trusted current-task identity (no object-capability argument).
//!
//! [adr-0030]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0030-syscall-abi.md
//! [adr-0031]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0031-initial-syscall-set.md
//! [adr-0021]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0021-raw-pointer-scheduler-ipc-bridge.md
//! [principles]: https://github.com/HodeTech/Tyrne/blob/main/docs/standards/architectural-principles.md

use tyrne_hal::{Console, Mmu, VirtAddr};

use crate::cap::{CapError, CapHandle, CapObject, CapRights, CapabilityTable};
use crate::ipc::{ipc_recv, ipc_send, IpcQueues};
use crate::obj::EndpointArena;

use super::abi::{
    decode_required_cap_handle, decode_send_message, encode_recv_outcome, encode_send_outcome,
    SyscallArgs, SyscallEffect, SyscallNumber, SyscallReturn,
};
use super::error::SyscallError;
use super::user_access::{copy_from_probed_user, probe_user_pages, UserAccessWindow};

/// Maximum bytes `console_write` stages through its kernel stack buffer per
/// chunk. The handler validates the whole `[ptr, ptr + len)` range up front,
/// then copies and emits in chunks of this size — bounding the kernel-stack
/// footprint regardless of the userspace length argument.
const CONSOLE_WRITE_CHUNK: usize = 256;
/// Largest request accepted by syscall 5 after the capability check.
const MAX_CONSOLE_WRITE_LEN: usize = 4096;

/// Select the running task's bindings only when all three are present.
///
/// The BSP resolves the live address space before selection. Table pointers
/// are opaque to this function.
#[must_use]
pub fn select_task_bindings<Table, Space>(
    table: Option<Table>,
    window: Option<UserAccessWindow>,
    space: Option<Space>,
) -> Option<(Table, UserAccessWindow, Space)> {
    Some((table?, window?, space?))
}

/// Empty capability storage for a fail-closed caller, with no minting API.
#[derive(Default)]
pub struct FailClosedTable(CapabilityTable);

/// The capability table, access window and translation context selected
/// for one dispatch.
pub struct SyscallCaller<'a, Space> {
    table: &'a mut CapabilityTable,
    window: UserAccessWindow,
    space: &'a Space,
    is_current: bool,
}

impl<'a, Space> SyscallCaller<'a, Space> {
    /// Bind the complete context of a running task.
    ///
    /// # Safety
    ///
    /// The table, window and live address space must belong to this task.
    /// Within the window, every readable ordinary USER leaf must have
    /// initialized direct-mapped backing disjoint from the kernel's live
    /// buffers. Mappings and backing must stay stable and free of competing
    /// writes through dispatch. See [`super::user_access::copy_from_user`].
    #[must_use]
    // SAFETY: binding selects the task's actual trusted mappings. Neither
    // possession of the address-space value nor bounds checking proves
    // physical backing or its lifetime. Audit: UNSAFE-2026-0030.
    pub const unsafe fn bound(
        table: &'a mut CapabilityTable,
        window: UserAccessWindow,
        space: &'a Space,
    ) -> Self {
        Self {
            table,
            window,
            space,
            is_current: true,
        }
    }

    /// Bind a private EL1 console measurement with no running-task identity.
    ///
    /// # Safety
    ///
    /// The caller must supply a local table holding only the diagnostic
    /// console grant. Each readable ordinary USER leaf in the window must
    /// satisfy the backing, disjointness and stability requirements of
    /// [`Self::bound`] during the measurement.
    #[cfg(all(feature = "perf-bench", feature = "debug-console"))]
    #[must_use]
    // SAFETY: the diagnostic caller supplies the same backing proof as a
    // real task. Its local table and absent task identity confine effects.
    // Audit: UNSAFE-2026-0030.
    pub const unsafe fn diagnostic_console(
        table: &'a mut CapabilityTable,
        window: UserAccessWindow,
        space: &'a Space,
    ) -> Self {
        Self {
            table,
            window,
            space,
            is_current: false,
        }
    }

    /// Use an empty table and window when the task context is incomplete.
    #[must_use]
    pub const fn fail_closed(table: &'a mut FailClosedTable, bootstrap: &'a Space) -> Self {
        Self {
            table: &mut table.0,
            window: UserAccessWindow::empty(),
            space: bootstrap,
            is_current: false,
        }
    }
}

/// The kernel state a single syscall dispatch reads and mutates.
///
/// The BSP holds these borrows only for dispatch. The dispatcher resolves
/// capability names in the selected caller's table and reports control
/// effects before the BSP can switch tasks. [ADR-0021]
///
/// [ADR-0021]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0021-raw-pointer-scheduler-ipc-bridge.md
pub struct SyscallContext<'a, M: Mmu> {
    /// The endpoint arena that IPC resolves handles against.
    pub ep_arena: &'a mut EndpointArena,
    /// The IPC waiter-state queues.
    pub queues: &'a mut IpcQueues,
    /// The complete caller binding or its fail-closed substitute.
    pub caller: SyscallCaller<'a, M::AddressSpace>,
    /// The console an authorized debug syscall writes to.
    pub console: &'a dyn Console,
    /// Translates a user address through the selected caller's address space.
    pub mmu: &'a M,
}

/// Check all caller-local IPC arguments before contending for a shared
/// domain. True selects IPC dispatch. Keep the exclusive caller borrow
/// and validate the live assignment and queue inside the transaction.
///
/// # Errors
///
/// Return the existing typed rejection in ABI precedence order.
pub fn preflight_pinned<Space>(
    caller: &SyscallCaller<'_, Space>,
    args: SyscallArgs,
) -> Result<bool, SyscallError> {
    let cap = decode_required_cap_handle(args.args[0]);
    match SyscallNumber::decode(args.number) {
        Some(SyscallNumber::Send) => {
            crate::ipc::preflight_send(
                caller.table,
                cap,
                super::abi::decode_cap_handle(args.args[5]),
            )?;
        }
        Some(SyscallNumber::Recv) => {
            crate::ipc::validate_ep_cap(caller.table, cap, CapRights::RECV)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Execute one pinned syscall. Return a notification target only after
/// successful IPC commit. Release the shared domain before notification
/// and all guards before switching or exception return. The ABI is unchanged.
#[must_use]
pub fn dispatch_pinned<M: Mmu>(
    ipc: &mut crate::ipc::pinned::PinnedIpc,
    owner: crate::ipc::pinned::Owner,
    caller: SyscallCaller<'_, M::AddressSpace>,
    console: &dyn Console,
    mmu: &M,
    args: SyscallArgs,
) -> (SyscallEffect, Option<crate::ipc::pinned::Owner>) {
    let handle = decode_required_cap_handle(args.args[0]);
    let mut target = None;
    let effect = match SyscallNumber::decode(args.number) {
        Some(SyscallNumber::Send) => SyscallEffect::Resume(
            match ipc.send(
                handle,
                caller.table,
                decode_send_message(args.args),
                super::abi::decode_cap_handle(args.args[5]),
            ) {
                Ok((outcome, receiver)) => {
                    target = Some(receiver);
                    SyscallReturn::ok().with_payload::<0>(encode_send_outcome(outcome))
                }
                Err(e) => SyscallReturn::error(e.into()),
            },
        ),
        Some(SyscallNumber::Recv) => {
            SyscallEffect::Resume(match ipc.recv(owner, handle, caller.table) {
                Ok(outcome) => encode_recv_outcome(outcome),
                Err(e) => SyscallReturn::error(e.into()),
            })
        }
        _ => dispatch(
            &mut SyscallContext {
                ep_arena: &mut ipc.arena,
                queues: &mut ipc.queues,
                caller,
                console,
                mmu,
            },
            args,
        ),
    };
    (effect, target)
}

/// Decode and execute one syscall, returning the trampoline's next action.
///
/// **Panic-free on every syscall input.** An unrecognised number (including `0`
/// and number 5 without the `debug-console` feature) yields
/// [`SyscallError::BadSyscallNumber`]; every capability / pointer failure yields
/// a typed [`SyscallError`] as a value. No register-supplied value can drive
/// this function to `panic!` / `unwrap` / `expect`.
///
/// This property covers the dispatcher's response to the `SVC` register frame.
/// The BSP routes synchronous EL0 execution faults, such as a data abort, to
/// the kernel panic handler. On the single-core v1 system this halts the whole
/// kernel. Phase C defines the interim SMP stop policy before preemptive EL0.
/// Phase E owns per-task fault containment ([K3-4]).
///
/// [K3-4]: https://github.com/HodeTech/Tyrne/blob/main/docs/roadmap/phases/phase-c.md#carry-forwards-from-phase-b-closed-2026-06-01
#[must_use]
pub fn dispatch<M: Mmu>(ctx: &mut SyscallContext<'_, M>, args: SyscallArgs) -> SyscallEffect {
    let Some(number) = SyscallNumber::decode(args.number) else {
        // Absent numbers are rejected before any capability lookup.
        return SyscallEffect::Resume(SyscallReturn::error(SyscallError::BadSyscallNumber));
    };
    match number {
        SyscallNumber::Send => SyscallEffect::Resume(sys_send(ctx, args.args)),
        SyscallNumber::Recv => SyscallEffect::Resume(sys_recv(ctx, args.args)),
        // Control-plane: act on the caller's own task. These consult no
        // capability, so the empty fail-closed `caller_table` does not guard
        // them — gate #3 (T-026, H2) rejects them here when no EL0 task is
        // current (nothing to yield / exit). With a current task they return
        // the directive the BSP applies (real `yield_now` / termination is the
        // B6 wire-up).
        SyscallNumber::TaskYield => {
            if ctx.caller.is_current {
                SyscallEffect::Reschedule
            } else {
                SyscallEffect::Resume(SyscallReturn::error(SyscallError::NoCurrentTask))
            }
        }
        SyscallNumber::TaskExit => {
            if ctx.caller.is_current {
                SyscallEffect::Terminate(args.args[0])
            } else {
                SyscallEffect::Resume(SyscallReturn::error(SyscallError::NoCurrentTask))
            }
        }
        SyscallNumber::ConsoleWrite => SyscallEffect::Resume(sys_console_write(ctx, args.args)),
    }
}

/// `send` (number `1`): `ipc_send` on the endpoint capability in `x0`.
///
/// `x0` = endpoint cap handle, `x1` = `msg.label`, `x2`–`x4` = `msg.params`,
/// `x5` = transfer cap handle (or the null sentinel). The endpoint capability
/// check (`SEND` right, right kind, live object) happens inside [`ipc_send`];
/// its [`IpcError`][crate::ipc::IpcError] composes into [`SyscallError::Ipc`].
fn sys_send<M: Mmu>(ctx: &mut SyscallContext<'_, M>, args: [u64; 6]) -> SyscallReturn {
    let ep_cap = decode_required_cap_handle(args[0]);
    let msg = decode_send_message(args);
    let transfer = super::abi::decode_cap_handle(args[5]);
    // Disjoint field reborrows: ep_arena / queues / caller_table are distinct
    // fields, so the three `&mut` reborrows do not alias.
    match ipc_send(
        &mut *ctx.ep_arena,
        &mut *ctx.queues,
        ep_cap,
        &mut *ctx.caller.table,
        msg,
        transfer,
    ) {
        Ok(outcome) => SyscallReturn::ok().with_payload::<0>(encode_send_outcome(outcome)),
        Err(e) => SyscallReturn::error(SyscallError::from(e)),
    }
}

/// `recv` (number `2`): `ipc_recv` on the endpoint capability in `x0`.
///
/// `x0` = endpoint cap handle. On success the message + optional transferred
/// capability pack into `x1`–`x6` per [`encode_recv_outcome`]. The endpoint
/// capability check (`RECV` right, right kind, live object) happens inside
/// [`ipc_recv`]; its error composes into [`SyscallError::Ipc`].
fn sys_recv<M: Mmu>(ctx: &mut SyscallContext<'_, M>, args: [u64; 6]) -> SyscallReturn {
    let ep_cap = decode_required_cap_handle(args[0]);
    match ipc_recv(
        &mut *ctx.ep_arena,
        &mut *ctx.queues,
        ep_cap,
        &mut *ctx.caller.table,
    ) {
        Ok(outcome) => encode_recv_outcome(outcome),
        Err(e) => SyscallReturn::error(SyscallError::from(e)),
    }
}

/// `console_write` (number `5`, feature-gated): emit a user buffer to the console.
///
/// `x0` = debug-console cap handle, `x1` = user VA of the buffer, `x2` = length.
/// [`SyscallNumber::decode`] requires the `debug-console` feature. The cap
/// must resolve, be [`CapKind::DebugConsole`][crate::cap::CapKind::DebugConsole], and carry
/// [`CapRights::CONSOLE_WRITE`] (the [P1 / P4][principles] authority check).
/// After authorization, lengths over [`MAX_CONSOLE_WRITE_LEN`] are rejected
/// with [`SyscallError::BadArgument`] before validating or reading user memory.
/// A successful call returns the number of bytes accepted for best-effort
/// submission, which does not guarantee UART delivery.
///
/// [principles]: https://github.com/HodeTech/Tyrne/blob/main/docs/standards/architectural-principles.md
#[allow(
    clippy::cast_possible_truncation,
    reason = "Tyrne targets are 64-bit (aarch64 kernel / x86-64 host tests); \
              usize == u64, so the u64 register words → usize casts are lossless"
)]
fn sys_console_write<M: Mmu>(ctx: &mut SyscallContext<'_, M>, args: [u64; 6]) -> SyscallReturn {
    let cons_cap = decode_required_cap_handle(args[0]);
    let ptr = VirtAddr(args[1] as usize);
    let len = args[2] as usize;

    // Gate 1 — capability (authority). Validate before any output or any read
    // of the user buffer; a stale / wrong-kind / no-CONSOLE_WRITE cap returns a
    // typed Cap-family error with the console untouched.
    if let Err(e) = validate_debug_console_cap(&*ctx.caller.table, cons_cap) {
        return SyscallReturn::error(SyscallError::from(e));
    }

    if len > MAX_CONSOLE_WRITE_LEN {
        return SyscallReturn::error(SyscallError::BadArgument);
    }

    // Gate 2 — range (cheap first gate). Validate the WHOLE range up front.
    if let Err(e) = ctx.caller.window.validate(ptr, len) {
        return SyscallReturn::error(e);
    }

    // Gate 3 — per-page translation (gate #1, ADR-0038). PROBE every page the
    // whole buffer spans (translate through the task's AS + require USER) BEFORE
    // emitting any chunk, so a faulting buffer — including an in-window kernel
    // (non-USER) VA — emits nothing. Every chunk stays within this probed
    // range. The copy walk checks its own translations immediately before
    // reading the bytes.
    if len > 0 {
        if let Err(e) = probe_user_pages(
            ctx.mmu,
            ctx.caller.space,
            ptr,
            len,
            /* require_write */ false,
        ) {
            return SyscallReturn::error(e);
        }
    }

    // Copy and emit bounded chunks. Since chunk <= len - offset, the
    // complete probe covers every chunk, including one that crosses a page.
    let mut buf = [0u8; CONSOLE_WRITE_CHUNK];
    let mut offset: usize = 0;
    while offset < len {
        // `wrapping_sub` cannot wrap (offset < len) and satisfies the
        // arithmetic-side-effects lint; `min` bounds the chunk to the buffer.
        let remaining = len.wrapping_sub(offset);
        let chunk = core::cmp::min(remaining, CONSOLE_WRITE_CHUNK);
        let Some(chunk_ptr) = ptr.checked_add(offset) else {
            return SyscallReturn::error(SyscallError::FaultAddress);
        };
        if let Err(error) = ctx.caller.window.validate(chunk_ptr, chunk) {
            return SyscallReturn::error(error);
        }
        // SAFETY: the chunk is within the fully probed request and passed
        // its own range check. The bound caller guarantees stable ordinary
        // USER backing disjoint from buf. The helper translates and rechecks
        // each page before reading. Audit: UNSAFE-2026-0030.
        if let Err(e) = unsafe {
            copy_from_probed_user(ctx.mmu, ctx.caller.space, chunk_ptr, &mut buf[..chunk])
        } {
            return SyscallReturn::error(e);
        }
        ctx.console.write_bytes(&buf[..chunk]);
        let Some(next) = offset.checked_add(chunk) else {
            return SyscallReturn::error(SyscallError::FaultAddress);
        };
        offset = next;
    }

    // x1 = bytes accepted for best-effort submission.
    SyscallReturn::ok().with_payload::<0>(len as u64)
}

/// Validate that `cons_cap` authorises a console write: it must resolve in the
/// caller's table, name the [`CapKind::DebugConsole`][crate::cap::CapKind::DebugConsole] singleton, and carry the
/// [`CapRights::CONSOLE_WRITE`] right.
///
/// Returns the in-kernel [`CapError`] so the caller composes it into
/// [`SyscallError::Cap`]. [`CapabilityTable::resolve_typed`] applies
/// the capability-validation order from [ADR-0030][adr-0030].
///
/// # Errors
///
/// - [`CapError::InvalidHandle`] — the handle did not resolve (stale / absent).
/// - [`CapError::WrongKind`] — the capability is not a debug-console capability.
/// - [`CapError::InsufficientRights`] — it lacks [`CapRights::CONSOLE_WRITE`].
///
/// [adr-0030]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0030-syscall-abi.md
fn validate_debug_console_cap(
    table: &CapabilityTable,
    cons_cap: CapHandle,
) -> Result<(), CapError> {
    table.resolve_typed(
        cons_cap,
        |object| matches!(object, CapObject::DebugConsole).then_some(()),
        CapRights::CONSOLE_WRITE,
    )
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::too_many_arguments,
    reason = "tests may use pragmas forbidden in production kernel code; \
              run_console_write threads the SyscallContext pieces"
)]
mod tests {
    #[cfg(feature = "debug-console")]
    use super::CONSOLE_WRITE_CHUNK;
    use super::{
        dispatch, select_task_bindings, FailClosedTable, SyscallCaller, SyscallContext,
        SyscallReturn,
    };
    use crate::cap::{CapHandle, CapObject, CapRights, Capability, CapabilityTable};
    use crate::ipc::IpcError;
    use crate::ipc::IpcQueues;
    use crate::obj::endpoint::{create_endpoint, Endpoint, EndpointArena};
    use crate::syscall::abi::{
        decode_cap_handle, encode_cap_handle, SyscallArgs, SyscallEffect, SyscallNumber,
        NULL_CAP_HANDLE, RECV_OUTCOME_PENDING, RECV_OUTCOME_RECEIVED, SEND_OUTCOME_ENQUEUED,
    };
    use crate::syscall::error::SyscallError;
    use crate::syscall::user_access::UserAccessWindow;
    #[cfg(feature = "debug-console")]
    use tyrne_hal::MappingFlags;
    #[cfg(feature = "debug-console")]
    use tyrne_hal::VirtAddr;
    use tyrne_hal::{Mmu, PhysAddr, PhysFrame};
    #[cfg(feature = "debug-console")]
    use tyrne_test_hal::FakeUserMem;
    use tyrne_test_hal::{FakeAddressSpace, FakeConsole, FakeMmu};

    #[cfg(feature = "debug-console")]
    const ABI_CONSOLE_LIMIT: usize = 4096;

    // ── fixtures ─────────────────────────────────────────────────────────────

    fn bind_test_caller<'a>(
        table: &'a mut CapabilityTable,
        window: UserAccessWindow,
        task_as: &'a FakeAddressSpace,
    ) -> SyscallCaller<'a, FakeAddressSpace> {
        // SAFETY: the test pairs the table with its own fake address
        // space. Admitted leaves refer to live FakeUserMem pages, separate
        // from the kernel buffer and stable until dispatch returns.
        unsafe { SyscallCaller::bound(table, window, task_as) }
    }

    /// Mint a debug-console capability with `CONSOLE_WRITE` in a fresh table,
    /// returning `(table, handle)`.
    fn table_with_console_cap() -> (CapabilityTable, CapHandle) {
        let mut table = CapabilityTable::new();
        let h = table
            .insert_root(Capability::new(
                CapRights::CONSOLE_WRITE,
                CapObject::DebugConsole,
            ))
            .unwrap();
        (table, h)
    }

    /// A `SyscallArgs` whose number is `n` and whose arg words are `args`.
    fn call(n: SyscallNumber, args: [u64; 6]) -> SyscallArgs {
        SyscallArgs {
            number: n.as_u64(),
            args,
        }
    }

    /// A `FakeMmu` + empty address space for syscalls that never copy from user
    /// (everything except `console_write`). Both returned values must outlive
    /// the `SyscallContext` that borrows them.
    fn empty_mmu_as() -> (FakeMmu, <FakeMmu as Mmu>::AddressSpace) {
        let mmu = FakeMmu::new();
        // SAFETY: FakeMmu::create_address_space stores the root, never derefs it.
        let as_ =
            unsafe { mmu.create_address_space(PhysFrame::from_aligned(PhysAddr(0x1000)).unwrap()) };
        (mmu, as_)
    }

    /// Dispatch a `console_write` of `[ptr, len)` (cap word `cap_word`) against
    /// the given translation surface + window, returning the effect. Folds the
    /// per-test `ep_arena` / `queues` (unused by `console_write`) + the context
    /// construction so each console test reads as a one-liner.
    fn run_console_write(
        table: &mut CapabilityTable,
        console: &FakeConsole,
        mmu: &FakeMmu,
        task_as: &FakeAddressSpace,
        window: UserAccessWindow,
        cap_word: u64,
        ptr: u64,
        len: u64,
    ) -> SyscallEffect {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(table, window, task_as),
            console,
            mmu,
        };
        dispatch(
            &mut ctx,
            call(SyscallNumber::ConsoleWrite, [cap_word, ptr, len, 0, 0, 0]),
        )
    }

    // ── number decode ────────────────────────────────────────────────────────

    #[test]
    fn bad_number_zero_returns_bad_syscall_number_touching_nothing() {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        let effect = dispatch(
            &mut ctx,
            SyscallArgs {
                number: 0,
                args: [0; 6],
            },
        );
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, SyscallError::BadSyscallNumber.as_status());
            }
            other => panic!("expected Resume(BadSyscallNumber), got {other:?}"),
        }
        assert!(console.captured().is_empty());
    }

    #[test]
    fn out_of_range_number_returns_bad_syscall_number() {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        let effect = dispatch(
            &mut ctx,
            SyscallArgs {
                number: 99,
                args: [0; 6],
            },
        );
        assert_eq!(
            effect,
            SyscallEffect::Resume(super::SyscallReturn::error(SyscallError::BadSyscallNumber))
        );
    }

    // ── control-plane routing ────────────────────────────────────────────────

    #[cfg(all(feature = "perf-bench", feature = "debug-console"))]
    #[test]
    fn diagnostic_console_cannot_yield_or_exit_a_task() {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let (mut table, _) = table_with_console_cap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        // SAFETY: this exclusive table has only the console grant. The
        // empty window allows no reads, and its address space stays live.
        // The safe fallback cannot retain the grant this test exercises.
        // Audit: UNSAFE-2026-0030.
        let caller = unsafe {
            SyscallCaller::diagnostic_console(&mut table, UserAccessWindow::empty(), &task_as)
        };
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller,
            console: &console,
            mmu: &mmu,
        };
        for number in [SyscallNumber::TaskYield, SyscallNumber::TaskExit] {
            assert_eq!(
                dispatch(&mut ctx, call(number, [0; 6])),
                SyscallEffect::Resume(SyscallReturn::error(SyscallError::NoCurrentTask))
            );
        }
    }

    #[test]
    fn task_yield_routes_to_reschedule() {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        assert_eq!(
            dispatch(&mut ctx, call(SyscallNumber::TaskYield, [0; 6])),
            SyscallEffect::Reschedule
        );
    }

    #[test]
    fn task_exit_routes_to_terminate_with_code() {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        assert_eq!(
            dispatch(
                &mut ctx,
                call(SyscallNumber::TaskExit, [0x2A, 0, 0, 0, 0, 0])
            ),
            SyscallEffect::Terminate(0x2A)
        );
    }

    // ── control-plane fail-closed (gate #3 / T-026, H2) ──────────────────────

    #[test]
    fn caller_binding_requires_all_three_inputs() {
        let mut table = CapabilityTable::new();
        let mut fallback = FailClosedTable::default();
        let (mmu, task_as) = empty_mmu_as();
        // SAFETY: this distinct root is an opaque identity in FakeMmu.
        let bootstrap =
            unsafe { mmu.create_address_space(PhysFrame::from_aligned(PhysAddr(0x2000)).unwrap()) };
        let window = UserAccessWindow::new(tyrne_hal::VirtAddr(0x8000), 4096);
        let table_identity = core::ptr::from_ref(&table);
        let fallback_identity = core::ptr::from_ref(&fallback.0);

        for mask in 0..8 {
            let selected = select_task_bindings(
                (mask & 1 != 0).then_some(&mut table),
                (mask & 2 != 0).then_some(window),
                (mask & 4 != 0).then_some(&task_as),
            );
            let caller = match selected {
                Some((table, window, space)) => bind_test_caller(table, window, space),
                None => SyscallCaller::fail_closed(&mut fallback, &bootstrap),
            };
            let table_actual = core::ptr::from_ref(&*caller.table);
            assert_eq!(caller.is_current, mask == 7);
            if mask == 7 {
                assert_eq!(table_actual, table_identity);
                assert_eq!(caller.window, window);
                assert!(core::ptr::eq(
                    core::ptr::from_ref(caller.space),
                    core::ptr::from_ref(&task_as)
                ));
            } else {
                assert_eq!(table_actual, fallback_identity);
                assert_eq!(caller.window, UserAccessWindow::empty());
                assert!(core::ptr::eq(
                    core::ptr::from_ref(caller.space),
                    core::ptr::from_ref(&bootstrap)
                ));
            }
            // Both the fallback and a legitimate current task can have empty tables.
            assert!(caller.table.lookup(CapHandle::from_raw(0, 0)).is_err());
        }
        assert_ne!(
            mmu.address_space_root(&task_as),
            mmu.address_space_root(&bootstrap)
        );
    }

    #[test]
    fn task_yield_with_no_current_task_fails_closed() {
        // Control-plane consults no capability, so the empty fail-closed table
        // cannot guard it; the dispatcher rejects task_yield with NoCurrentTask
        // when no EL0 task is current (nothing to yield) — not Reschedule.
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = FailClosedTable::default();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: SyscallCaller::fail_closed(&mut table, &task_as),
            console: &console,
            mmu: &mmu,
        };
        let effect = dispatch(&mut ctx, call(SyscallNumber::TaskYield, [0; 6]));
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, SyscallError::NoCurrentTask.as_status());
            }
            other => panic!("expected Resume(NoCurrentTask), not Reschedule, got {other:?}"),
        }
    }

    #[test]
    fn task_exit_with_no_current_task_fails_closed() {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = FailClosedTable::default();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: SyscallCaller::fail_closed(&mut table, &task_as),
            console: &console,
            mmu: &mmu,
        };
        let effect = dispatch(
            &mut ctx,
            call(SyscallNumber::TaskExit, [0x2A, 0, 0, 0, 0, 0]),
        );
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, SyscallError::NoCurrentTask.as_status());
            }
            other => panic!("expected Resume(NoCurrentTask), not Terminate, got {other:?}"),
        }
    }

    #[test]
    fn incomplete_binding_context_fails_closed_on_both_planes() {
        // A live table without a window is incomplete.
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let (mut task_table, task_cap) = table_with_console_cap();
        let mut fallback = FailClosedTable::default();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let caller = match select_task_bindings(Some(&mut task_table), None, Some(&task_as)) {
            Some((table, window, space)) => bind_test_caller(table, window, space),
            None => SyscallCaller::fail_closed(&mut fallback, &task_as),
        };
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller,
            console: &console,
            mmu: &mmu,
        };

        let cap_word = encode_cap_handle(Some(task_cap));
        for number in [SyscallNumber::Send, SyscallNumber::Recv] {
            assert_eq!(
                dispatch(&mut ctx, call(number, [cap_word, 0, 0, 0, 0, 0])),
                SyscallEffect::Resume(SyscallReturn::error(SyscallError::Ipc(
                    IpcError::StaleHandle
                ))),
            );
        }
        #[cfg(feature = "debug-console")]
        {
            // Data-plane: console_write fails closed via the empty table (the cap
            // gate rejects before the window / translate is ever consulted).
            match dispatch(
                &mut ctx,
                call(
                    SyscallNumber::ConsoleWrite,
                    [cap_word, 0x40_0000, 5, 0, 0, 0],
                ),
            ) {
                SyscallEffect::Resume(r) => assert_eq!(
                    r.status,
                    SyscallError::Cap(crate::cap::CapError::InvalidHandle).as_status(),
                    "data-plane console_write must fail closed on an incomplete binding"
                ),
                other => panic!("expected Resume(InvalidHandle), got {other:?}"),
            }
            assert!(
                console.captured().is_empty(),
                "no byte may be emitted from the incomplete-binding fallback context"
            );
        }

        // Control-plane: task_yield fails closed via the current-task gate
        // (the empty table cannot guard it — it consults no capability).
        match dispatch(&mut ctx, call(SyscallNumber::TaskYield, [0; 6])) {
            SyscallEffect::Resume(r) => assert_eq!(
                r.status,
                SyscallError::NoCurrentTask.as_status(),
                "control-plane task_yield must fail closed on an incomplete binding"
            ),
            other => panic!("expected Resume(NoCurrentTask), not Reschedule, got {other:?}"),
        }
        assert!(ctx.caller.table.lookup(CapHandle::from_raw(0, 0)).is_err());
    }

    // ── send / recv ──────────────────────────────────────────────────────────

    #[test]
    fn typed_pinned_rejections_precede_shared_contention() {
        use crate::ipc::pinned::{Owner, PinnedIpc};
        use crate::obj::TaskHandle;
        use crate::sync::IrqLock;
        use tyrne_test_hal::FakeCpu;
        let mut ipc = PinnedIpc::default();
        let (mut tx, mut rx) = (CapabilityTable::new(), CapabilityTable::new());
        let who = Owner {
            cpu: 1,
            task: TaskHandle::test_handle(1, 7),
        };
        let (s, _) = ipc.grant(&mut tx, &mut rx, who).unwrap();
        let wrong = tx
            .insert_root(Capability::new(CapRights::SEND, CapObject::Task(who.task)))
            .unwrap();
        let s = encode_cap_handle(Some(s));
        let (_, space) = empty_mmu_as();
        let caller = bind_test_caller(&mut tx, UserAccessWindow::empty(), &space);
        let lock = IrqLock::new(ipc);
        let preflight = |num, cap, transfer| {
            super::preflight_pinned(&caller, call(num, [cap, 0, 0, 0, 0, transfer]))
        };
        lock.test_transaction(&FakeCpu::new(), |_| {
            for (number, handle, error) in [
                (SyscallNumber::Send, NULL_CAP_HANDLE, IpcError::StaleHandle),
                (
                    SyscallNumber::Send,
                    encode_cap_handle(Some(wrong)),
                    IpcError::WrongObjectKind,
                ),
                (SyscallNumber::Recv, s, IpcError::MissingRight),
                (SyscallNumber::Send, s, IpcError::InvalidTransferCap),
            ] {
                assert_eq!(preflight(number, handle, s), Err(SyscallError::Ipc(error)));
            }
            assert_eq!(preflight(SyscallNumber::Send, s, NULL_CAP_HANDLE), Ok(true));
            assert_eq!(preflight(SyscallNumber::TaskExit, s, s), Ok(false));
        })
        .unwrap();
        assert!(tx.lookup(wrong).is_ok());
    }

    #[test]
    fn pinned_dispatch_notifies_only_after_transfer_and_preserves_failed_retry() {
        use crate::ipc::pinned::{Owner, PinnedIpc};
        use crate::obj::TaskHandle;
        let owner = |cpu| Owner {
            cpu,
            task: TaskHandle::test_handle(1, 7),
        };
        let (mut tx, mut rx) = (CapabilityTable::new(), CapabilityTable::new());
        let mut ipc = PinnedIpc::default();
        let (s, r) = ipc.grant(&mut tx, &mut rx, owner(1)).unwrap();
        let token = |t: &mut CapabilityTable| {
            t.insert_root(Capability::new(
                CapRights::TRANSFER,
                CapObject::Task(owner(0).task),
            ))
            .unwrap()
        };
        let one = token(&mut tx);
        let two = token(&mut tx);
        let (mmu, space) = empty_mmu_as();
        let mut invoke = |cpu, table: &mut CapabilityTable, args| {
            let caller = bind_test_caller(table, UserAccessWindow::empty(), &space);
            let (effect, notify) = super::dispatch_pinned(
                &mut ipc,
                owner(cpu),
                caller,
                &FakeConsole::new(),
                &mmu,
                args,
            );
            let SyscallEffect::Resume(result) = effect else {
                panic!("unexpected suspension")
            };
            (result, notify)
        };
        let recv = || {
            call(
                SyscallNumber::Recv,
                [encode_cap_handle(Some(r)), 0, 0, 0, 0, 0],
            )
        };
        let send = |cap| {
            call(
                SyscallNumber::Send,
                [
                    encode_cap_handle(Some(s)),
                    9,
                    1,
                    2,
                    3,
                    encode_cap_handle(Some(cap)),
                ],
            )
        };
        assert_eq!(
            invoke(1, &mut rx, recv()),
            (
                SyscallReturn::ok().with_payload::<0>(RECV_OUTCOME_PENDING),
                None
            )
        );
        assert_eq!(
            invoke(0, &mut tx, send(one)),
            (SyscallReturn::ok(), Some(owner(1)))
        );
        assert!(tx.lookup(one).is_err());
        assert_eq!(
            invoke(0, &mut tx, send(two)),
            (
                SyscallReturn::error(SyscallError::Ipc(IpcError::QueueFull)),
                None
            )
        );
        assert!(tx.lookup(two).is_ok());
        let (result, notify) = invoke(1, &mut rx, recv());
        assert_eq!((result.status, notify), (0, None));
        assert_eq!(result.payload[..5], [RECV_OUTCOME_RECEIVED, 9, 1, 2, 3]);
        assert_eq!(
            rx.lookup(decode_cap_handle(result.payload[5]).unwrap())
                .unwrap()
                .object(),
            CapObject::Task(owner(0).task)
        );
        assert_eq!(
            invoke(0, &mut tx, send(two)),
            (
                SyscallReturn::ok().with_payload::<0>(SEND_OUTCOME_ENQUEUED),
                Some(owner(1))
            )
        );
        assert!(tx.lookup(two).is_err());
    }

    #[test]
    fn send_with_no_receiver_enqueues_and_returns_ok() {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let ep_cap = table
            .insert_root(Capability::new(
                CapRights::SEND | CapRights::RECV,
                CapObject::Endpoint(ep),
            ))
            .unwrap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        let cap_word = encode_cap_handle(Some(ep_cap));
        let effect = dispatch(
            &mut ctx,
            call(
                SyscallNumber::Send,
                [cap_word, 0xAB, 1, 2, 3, encode_cap_handle(None)],
            ),
        );
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, 0, "send must succeed");
                assert_eq!(r.payload[0], SEND_OUTCOME_ENQUEUED);
            }
            other => panic!("expected Resume, got {other:?}"),
        }
    }

    #[test]
    fn send_without_send_right_returns_typed_ipc_missing_right() {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        // RECV only — no SEND. ipc_send → MissingRight → SyscallError::Ipc.
        let ep_cap = table
            .insert_root(Capability::new(CapRights::RECV, CapObject::Endpoint(ep)))
            .unwrap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        let cap_word = encode_cap_handle(Some(ep_cap));
        let effect = dispatch(
            &mut ctx,
            call(
                SyscallNumber::Send,
                [cap_word, 0, 0, 0, 0, encode_cap_handle(None)],
            ),
        );
        match effect {
            SyscallEffect::Resume(r) => assert_eq!(
                r.status,
                SyscallError::Ipc(crate::ipc::IpcError::MissingRight).as_status()
            ),
            other => panic!("expected Resume(error), got {other:?}"),
        }
    }

    #[test]
    fn recv_of_enqueued_message_unpacks_into_registers() {
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let ep_cap = table
            .insert_root(Capability::new(
                CapRights::SEND | CapRights::RECV,
                CapObject::Endpoint(ep),
            ))
            .unwrap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        let cap_word = encode_cap_handle(Some(ep_cap));
        // Enqueue a message via the send syscall.
        let _ = dispatch(
            &mut ctx,
            call(
                SyscallNumber::Send,
                [cap_word, 0x55, 7, 8, 9, encode_cap_handle(None)],
            ),
        );
        // Receive it back.
        let effect = dispatch(
            &mut ctx,
            call(SyscallNumber::Recv, [cap_word, 0, 0, 0, 0, 0]),
        );
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, 0);
                assert_eq!(r.payload[0], RECV_OUTCOME_RECEIVED); // x1
                assert_eq!(r.payload[1], 0x55); // x2 label
                assert_eq!(r.payload[2], 7); // x3 param0
                assert_eq!(r.payload[3], 8); // x4 param1
                assert_eq!(r.payload[4], 9); // x5 param2
            }
            other => panic!("expected Resume(Received), got {other:?}"),
        }
    }

    // ── review-round follow-up: end-to-end transfer + Pending + chunk boundary ─
    //
    // These close the dispatch-level coverage gaps the T-021 review-round
    // surfaced: the transfer-cap wiring (x5 decode → ipc_send cap_take, and
    // ipc_recv install → x6 pack) had no through-dispatch test, nor did the
    // RecvOutcome::Pending register packing or the exact one-chunk boundary.

    #[test]
    fn send_with_transfer_cap_then_recv_returns_cap_in_x6() {
        // Exercises the x5 transfer-handle decode → `ipc_send` `cap_take` AND the
        // `ipc_recv` → `encode_recv_outcome` x6 cap-pack, end-to-end through
        // `dispatch` — wiring no existing dispatch test covered (every other send
        // test passes the null sentinel; the recv test never asserts x6).
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        // ep1: the comm endpoint (SEND|RECV). ep2: the object whose cap we move.
        let ep1 = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let ep2 = create_endpoint(&mut ep_arena, Endpoint::new(1)).unwrap();
        let ep_cap = table
            .insert_root(Capability::new(
                CapRights::SEND | CapRights::RECV,
                CapObject::Endpoint(ep1),
            ))
            .unwrap();
        // The transferred cap needs the TRANSFER right (ipc_send enforces it).
        let xfer_cap = table
            .insert_root(Capability::new(
                CapRights::TRANSFER,
                CapObject::Endpoint(ep2),
            ))
            .unwrap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        let ep_word = encode_cap_handle(Some(ep_cap));

        // send with the transfer handle in x5.
        let send_effect = dispatch(
            &mut ctx,
            call(
                SyscallNumber::Send,
                [ep_word, 0x77, 0, 0, 0, encode_cap_handle(Some(xfer_cap))],
            ),
        );
        assert!(
            matches!(send_effect, SyscallEffect::Resume(r) if r.status == 0),
            "send-with-transfer must succeed, got {send_effect:?}"
        );
        // The transferred cap left the sender's table (cap_take).
        assert!(
            ctx.caller.table.lookup(xfer_cap).is_err(),
            "transferred cap must be taken out of the sender's table"
        );

        // recv collects the message AND the transferred cap (x6).
        let recv_effect = dispatch(
            &mut ctx,
            call(SyscallNumber::Recv, [ep_word, 0, 0, 0, 0, 0]),
        );
        let SyscallEffect::Resume(r) = recv_effect else {
            panic!("expected Resume from recv, got {recv_effect:?}");
        };
        assert_eq!(r.status, 0);
        assert_eq!(r.payload[0], RECV_OUTCOME_RECEIVED); // x1
        assert_eq!(r.payload[1], 0x77); // x2 label
                                        // x6 carries the transferred cap as a non-null handle that resolves.
        assert_ne!(r.payload[5], NULL_CAP_HANDLE, "x6 must carry a real handle");
        let received = decode_cap_handle(r.payload[5]).expect("x6 decodes to Some(handle)");
        assert!(
            ctx.caller.table.lookup(received).is_ok(),
            "the transferred cap must be installed in the receiver's table"
        );
    }

    #[test]
    fn send_with_stale_transfer_handle_returns_invalid_transfer_cap() {
        // A valid endpoint cap but a transfer handle (x5) that resolves to
        // nothing: `ipc_send`'s transfer pre-flight returns `InvalidTransferCap`,
        // composing into `SyscallError::Ipc(InvalidTransferCap)` (status 0x205).
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let ep_cap = table
            .insert_root(Capability::new(CapRights::SEND, CapObject::Endpoint(ep)))
            .unwrap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        // x5 = a handle naming no live slot (index far past CAP_TABLE_CAPACITY).
        let stale_xfer = encode_cap_handle(Some(CapHandle::from_raw(50, 7)));
        let effect = dispatch(
            &mut ctx,
            call(
                SyscallNumber::Send,
                [encode_cap_handle(Some(ep_cap)), 0, 0, 0, 0, stale_xfer],
            ),
        );
        match effect {
            SyscallEffect::Resume(r) => assert_eq!(
                r.status,
                SyscallError::Ipc(IpcError::InvalidTransferCap).as_status()
            ),
            other => panic!("expected Resume(InvalidTransferCap), got {other:?}"),
        }
    }

    #[test]
    fn recv_with_no_sender_returns_pending_packing() {
        // recv on an endpoint with no waiting sender returns RecvOutcome::Pending:
        // status Ok, x1 = pending code, x2..x7 zeroed (deterministic).
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let ep_cap = table
            .insert_root(Capability::new(CapRights::RECV, CapObject::Endpoint(ep)))
            .unwrap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let mut ctx = SyscallContext {
            ep_arena: &mut ep_arena,
            queues: &mut queues,
            caller: bind_test_caller(&mut table, UserAccessWindow::empty(), &task_as),
            console: &console,
            mmu: &mmu,
        };
        let effect = dispatch(
            &mut ctx,
            call(
                SyscallNumber::Recv,
                [encode_cap_handle(Some(ep_cap)), 0, 0, 0, 0, 0],
            ),
        );
        let SyscallEffect::Resume(r) = effect else {
            panic!("expected Resume(Pending), got {effect:?}");
        };
        assert_eq!(r.status, 0);
        assert_eq!(r.payload[0], RECV_OUTCOME_PENDING); // x1
        assert_eq!(
            &r.payload[1..],
            &[0, 0, 0, 0, 0, 0],
            "x2..x7 must be zeroed on Pending"
        );
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_exactly_one_chunk_emits_all_bytes() {
        // Boundary: len == CONSOLE_WRITE_CHUNK exercises the `offset < len` loop
        // termination exactly — one chunk, then offset == len.
        let (mut table, cons_cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let payload: Vec<u8> = (0..CONSOLE_WRITE_CHUNK).map(|i| (i % 251) as u8).collect();
        let mem = FakeUserMem::new(0x40_0000, 1, MappingFlags::USER | MappingFlags::WRITE);
        mem.write(0, &payload);
        let effect = run_console_write(
            &mut table,
            &console,
            mem.mmu(),
            mem.address_space(),
            UserAccessWindow::new(VirtAddr(mem.base_va()), mem.region_len()),
            encode_cap_handle(Some(cons_cap)),
            mem.base_va() as u64,
            payload.len() as u64,
        );
        match effect {
            SyscallEffect::Resume(r) => assert_eq!(r.payload[0], CONSOLE_WRITE_CHUNK as u64),
            other => panic!("expected Resume(ok), got {other:?}"),
        }
        assert_eq!(console.captured(), payload);
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_accepts_its_exact_byte_limit() {
        let (mut table, cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let mem = FakeUserMem::new(0x40_0000, 2, MappingFlags::USER | MappingFlags::WRITE);
        let bytes = vec![0x5A; ABI_CONSOLE_LIMIT];
        // An unaligned buffer of exactly one page spans two mappings.
        mem.write(1, &bytes);
        let effect = run_console_write(
            &mut table,
            &console,
            mem.mmu(),
            mem.address_space(),
            UserAccessWindow::new(VirtAddr(mem.base_va()), mem.region_len()),
            encode_cap_handle(Some(cap)),
            (mem.base_va() + 1) as u64,
            bytes.len() as u64,
        );
        assert_eq!(
            effect,
            SyscallEffect::Resume(SyscallReturn::ok().with_payload::<0>(bytes.len() as u64))
        );
        assert_eq!(console.captured(), bytes);

        let rejected_console = FakeConsole::new();
        let effect = run_console_write(
            &mut table,
            &rejected_console,
            mem.mmu(),
            mem.address_space(),
            UserAccessWindow::new(VirtAddr(mem.base_va()), mem.region_len()),
            encode_cap_handle(Some(cap)),
            (mem.base_va() + 1) as u64,
            (ABI_CONSOLE_LIMIT + 1) as u64,
        );
        assert_eq!(
            effect,
            SyscallEffect::Resume(SyscallReturn::error(SyscallError::BadArgument))
        );
        assert!(rejected_console.captured().is_empty());
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_checks_authority_before_rejecting_oversized_requests() {
        let (mut table, cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let (mmu, space) = empty_mmu_as();
        // A validly authorized oversize call reports BadArgument even if the
        // range would fault. Without authority, the same length reports the
        // capability error. No request here reaches a user-memory read.
        for (word, expected) in [
            (encode_cap_handle(Some(cap)), SyscallError::BadArgument),
            (
                NULL_CAP_HANDLE,
                SyscallError::Cap(crate::cap::CapError::InvalidHandle),
            ),
        ] {
            let effect = run_console_write(
                &mut table,
                &console,
                &mmu,
                &space,
                UserAccessWindow::empty(),
                word,
                u64::MAX,
                (ABI_CONSOLE_LIMIT + 1) as u64,
            );
            assert_eq!(
                effect,
                SyscallEffect::Resume(SyscallReturn::error(expected))
            );
            assert!(console.captured().is_empty());
        }
        let empty = run_console_write(
            &mut table,
            &console,
            &mmu,
            &space,
            UserAccessWindow::empty(),
            encode_cap_handle(Some(cap)),
            u64::MAX,
            0,
        );
        assert_eq!(empty, SyscallEffect::Resume(SyscallReturn::ok()));
        assert!(console.captured().is_empty());
    }

    // ── console_write: capability gate ───────────────────────────────────────

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_with_no_cap_returns_cap_invalid_handle_no_output() {
        // The cap gate fails first, before any range/translate — so an empty
        // translation surface + a never-read buffer pointer suffice.
        let mut table = CapabilityTable::new(); // empty: handle resolves to nothing
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let bogus = encode_cap_handle(Some(CapHandle::from_raw(0, 0)));
        let effect = run_console_write(
            &mut table,
            &console,
            &mmu,
            &task_as,
            UserAccessWindow::empty(),
            bogus,
            0x40_0000,
            5,
        );
        match effect {
            SyscallEffect::Resume(r) => assert_eq!(
                r.status,
                SyscallError::Cap(crate::cap::CapError::InvalidHandle).as_status()
            ),
            other => panic!("expected Resume(Cap error), got {other:?}"),
        }
        assert!(
            console.captured().is_empty(),
            "no byte may be emitted when the capability check fails"
        );
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_with_wrong_kind_cap_returns_cap_wrong_kind() {
        let mut ep_arena = EndpointArena::default();
        let mut table = CapabilityTable::new();
        // An endpoint cap where a debug-console cap is required.
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let wrong = table
            .insert_root(Capability::new(
                CapRights::CONSOLE_WRITE, // even with the right bit, wrong kind
                CapObject::Endpoint(ep),
            ))
            .unwrap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let effect = run_console_write(
            &mut table,
            &console,
            &mmu,
            &task_as,
            UserAccessWindow::empty(),
            encode_cap_handle(Some(wrong)),
            0x40_0000,
            2,
        );
        match effect {
            SyscallEffect::Resume(r) => assert_eq!(
                r.status,
                SyscallError::Cap(crate::cap::CapError::WrongKind).as_status()
            ),
            other => panic!("expected Resume(WrongKind), got {other:?}"),
        }
        assert!(console.captured().is_empty());
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_checks_kind_before_a_missing_write_right() {
        let mut ep_arena = EndpointArena::default();
        let mut table = CapabilityTable::new();
        // An endpoint cap where a debug-console cap is required.
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let wrong = table
            .insert_root(Capability::new(CapRights::empty(), CapObject::Endpoint(ep)))
            .unwrap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let effect = run_console_write(
            &mut table,
            &console,
            &mmu,
            &task_as,
            UserAccessWindow::empty(),
            encode_cap_handle(Some(wrong)),
            0x40_0000,
            2,
        );
        match effect {
            SyscallEffect::Resume(r) => assert_eq!(
                r.status,
                SyscallError::Cap(crate::cap::CapError::WrongKind).as_status()
            ),
            other => panic!("expected Resume(WrongKind), got {other:?}"),
        }
        assert!(console.captured().is_empty());
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_without_write_right_returns_insufficient_rights() {
        let mut table = CapabilityTable::new();
        // Debug-console cap WITHOUT the CONSOLE_WRITE right.
        let cap = table
            .insert_root(Capability::new(CapRights::empty(), CapObject::DebugConsole))
            .unwrap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        let effect = run_console_write(
            &mut table,
            &console,
            &mmu,
            &task_as,
            UserAccessWindow::empty(),
            encode_cap_handle(Some(cap)),
            0x40_0000,
            2,
        );
        match effect {
            SyscallEffect::Resume(r) => assert_eq!(
                r.status,
                SyscallError::Cap(crate::cap::CapError::InsufficientRights).as_status()
            ),
            other => panic!("expected Resume(InsufficientRights), got {other:?}"),
        }
        assert!(console.captured().is_empty());
    }

    // ── console_write: happy path + fault ────────────────────────────────────

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_emits_buffer_and_returns_byte_count() {
        let (mut table, cons_cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let message = b"tyrne: hello via console_write\n";
        let mem = FakeUserMem::new(0x40_0000, 1, MappingFlags::USER | MappingFlags::WRITE);
        mem.write(0, message);
        let effect = run_console_write(
            &mut table,
            &console,
            mem.mmu(),
            mem.address_space(),
            UserAccessWindow::new(VirtAddr(mem.base_va()), mem.region_len()),
            encode_cap_handle(Some(cons_cap)),
            mem.base_va() as u64,
            message.len() as u64,
        );
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, 0);
                assert_eq!(r.payload[0], message.len() as u64); // x1 = bytes written
            }
            other => panic!("expected Resume(ok), got {other:?}"),
        }
        assert_eq!(console.captured(), message);
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_spanning_multiple_chunks_emits_all_bytes() {
        // Exercise the chunking loop with a buffer larger than one chunk.
        let (mut table, cons_cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let len = CONSOLE_WRITE_CHUNK * 2 + 7;
        let payload: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let mem = FakeUserMem::new(0x40_0000, 1, MappingFlags::USER | MappingFlags::WRITE);
        mem.write(0, &payload);
        let effect = run_console_write(
            &mut table,
            &console,
            mem.mmu(),
            mem.address_space(),
            UserAccessWindow::new(VirtAddr(mem.base_va()), mem.region_len()),
            encode_cap_handle(Some(cons_cap)),
            mem.base_va() as u64,
            len as u64,
        );
        match effect {
            SyscallEffect::Resume(r) => assert_eq!(r.payload[0], len as u64),
            other => panic!("expected Resume(ok), got {other:?}"),
        }
        assert_eq!(console.captured(), payload);
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_out_of_range_buffer_faults_without_output() {
        // Cap passes, but the buffer pointer falls outside the window → the
        // range first-gate rejects before any translate. (No mapping needed.)
        let (mut table, cons_cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        // Window covers a different region than the buffer pointer (0x40_0000).
        let effect = run_console_write(
            &mut table,
            &console,
            &mmu,
            &task_as,
            UserAccessWindow::new(VirtAddr(0x50_0000), 16),
            encode_cap_handle(Some(cons_cap)),
            0x40_0000,
            11,
        );
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, SyscallError::FaultAddress.as_status());
            }
            other => panic!("expected Resume(FaultAddress), got {other:?}"),
        }
        assert!(
            console.captured().is_empty(),
            "a faulting buffer must emit nothing — the cap check passed but the range did not"
        );
    }

    // ── gate #1: confused-deputy + all-or-nothing (ADR-0038) ─────────────────

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_cap_ok_but_non_user_page_emits_nothing() {
        // THE confused-deputy regression: a holder of a valid debug-console cap
        // points at an in-window page that is mapped but NOT user-accessible
        // (the kernel-VA case under the legacy wide window, or any non-USER
        // leaf). The cap gate passes and the range gate passes, but the per-page
        // translate USER-check rejects it — nothing is emitted.
        let (mut table, cons_cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let mem = FakeUserMem::new(0x40_0000, 1, MappingFlags::WRITE); // mapped, NO USER bit
        mem.write(0, b"secret kernel bytes");
        let effect = run_console_write(
            &mut table,
            &console,
            mem.mmu(),
            mem.address_space(),
            UserAccessWindow::new(VirtAddr(mem.base_va()), mem.region_len()),
            encode_cap_handle(Some(cons_cap)),
            mem.base_va() as u64,
            19,
        );
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, SyscallError::FaultAddress.as_status());
            }
            other => panic!("expected Resume(FaultAddress), got {other:?}"),
        }
        assert!(
            console.captured().is_empty(),
            "a non-USER in-window page must emit nothing — the confused-deputy defence"
        );
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_multipage_second_page_unmapped_emits_nothing() {
        // All-or-nothing: page 0 is a valid USER page, the buffer spans into an
        // unmapped page 1. The up-front whole-range probe faults before any
        // chunk of page 0 is emitted.
        let (mut table, cons_cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let mem = FakeUserMem::new(0x40_0000, 1, MappingFlags::USER | MappingFlags::WRITE);
        mem.write(0, &[0xEE; 4096]);
        // Window spans two pages; only page 0 is mapped. The buffer starts late
        // in page 0 and runs into the unmapped page 1.
        let wide = UserAccessWindow::new(VirtAddr(mem.base_va()), 2 * 4096);
        let effect = run_console_write(
            &mut table,
            &console,
            mem.mmu(),
            mem.address_space(),
            wide,
            encode_cap_handle(Some(cons_cap)),
            (mem.base_va() + 4096 - 8) as u64,
            16, // 8 bytes in page 0, 8 in the unmapped page 1
        );
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, SyscallError::FaultAddress.as_status());
            }
            other => panic!("expected Resume(FaultAddress), got {other:?}"),
        }
        assert!(
            console.captured().is_empty(),
            "all-or-nothing: a later unmapped page must emit no prefix from page 0"
        );
    }

    #[test]
    #[cfg(feature = "debug-console")]
    fn console_write_rejects_a_later_page_before_submitting_the_first_full_chunk() {
        let (mut table, cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let page_size = tyrne_hal::PAGE_SIZE;
        let base = 0x40_0000;
        let mem = FakeUserMem::new(base, 1, MappingFlags::USER);
        let start = base + page_size - CONSOLE_WRITE_CHUNK;
        let effect = run_console_write(
            &mut table,
            &console,
            mem.mmu(),
            mem.address_space(),
            UserAccessWindow::new(VirtAddr(base), 2 * page_size),
            encode_cap_handle(Some(cap)),
            start as u64,
            (CONSOLE_WRITE_CHUNK + 1) as u64,
        );

        assert!(matches!(
            effect,
            SyscallEffect::Resume(result)
                if result.status == SyscallError::FaultAddress.as_status()
        ));
        assert!(console.captured().is_empty());
    }

    // ── feature-disabled console ───────────────────────────────────────────────────

    #[test]
    #[cfg(not(feature = "debug-console"))]
    fn console_write_number_is_rejected_without_debug_console() {
        // Feature-disabled dispatch rejects the number before checking even
        // a valid debug-console capability or looking at the buffer.
        let (mut table, cons_cap) = table_with_console_cap();
        let console = FakeConsole::new();
        let (mmu, task_as) = empty_mmu_as();
        // Number 5 directly (SyscallNumber::ConsoleWrite::as_u64() == 5).
        let effect = run_console_write(
            &mut table,
            &console,
            &mmu,
            &task_as,
            UserAccessWindow::empty(),
            encode_cap_handle(Some(cons_cap)),
            0x40_0000,
            4,
        );
        match effect {
            SyscallEffect::Resume(r) => {
                assert_eq!(r.status, SyscallError::BadSyscallNumber.as_status());
            }
            other => panic!("expected Resume(BadSyscallNumber), got {other:?}"),
        }
        assert!(console.captured().is_empty());
    }
}
