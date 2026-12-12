//! Cooperative scheduler — Milestone A5, [T-004].
//!
//! Design settled in [ADR-0019] (queue structure, yield semantics,
//! blocked-task representation, IPC bridge ownership). Generic over
//! `C: ContextSwitch` per [ADR-0020].
//!
//! # Overview
//!
//! - [`SchedQueue<N>`] — bounded FIFO of [`TaskHandle`]s.
//! - [`TaskState`] — per-task state enum (`Idle / Ready / Blocked`).
//! - [`Scheduler<C>`] — ready queue, per-task state, saved contexts, and
//!   the identity of the currently running task.
//!
//! The IPC bridge (`ipc_send_and_yield` / `ipc_recv_and_yield`) is an
//! orchestration layer on top of [`crate::ipc`]; the IPC module itself
//! remains ignorant of scheduling concerns.
//!
//! # Idle task
//!
//! Per [ADR-0026] (which supersedes [ADR-0022]'s *idle-task-location* axis;
//! the typed-error axis stands), the BSP registers a kernel idle task via
//! [`register_idle`] during boot. Idle lives in [`Scheduler::idle`] — a
//! dedicated `Option<TaskHandle>` slot — and is **never enqueued in the
//! ready queue**. The dispatcher consults `idle` only when
//! `ready.dequeue()` returns `None`, so idle never displaces a real Ready
//! task. With idle registered, [`SchedError::Deadlock`] is a defensive
//! return for "BSP forgot to call `register_idle`" / future preemption /
//! SMP edge cases — the v1 cooperative workload cannot reach it. The idle
//! task's entry function still loops `Cpu::wait_for_interrupt` +
//! `yield_now`; idle's `yield_now` becomes a no-op when nothing else is
//! Ready (the dispatcher falls back to `idle` again, which equals
//! `current` → fast-path return).
//!
//! ADR-0022's earlier shape (idle as a regular ready-queue resident via
//! [`add_task`]) was superseded after the 2026-05-06 QEMU smoke surfaced an
//! idle-dispatch regression: round-robin FIFO selected idle ahead of a
//! just-unblocked receiver and the kernel hung in `WFI`. See
//! [`docs/analysis/reviews/business-reviews/2026-05-06-B1-smoke-regression.md`]
//! for the incident report and ADR-0026 for the structural fix.
//!
//! [ADR-0022]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0022-idle-task-and-typed-scheduler-deadlock.md
//! [ADR-0026]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0026-idle-dispatch-fallback.md
//! [`docs/analysis/reviews/business-reviews/2026-05-06-B1-smoke-regression.md`]: https://github.com/HodeTech/Tyrne/blob/main/docs/analysis/reviews/business-reviews/2026-05-06-B1-smoke-regression.md
//!
//! [T-004]: https://github.com/HodeTech/Tyrne/blob/main/docs/analysis/tasks/phase-a/T-004-cooperative-scheduler.md
//! [ADR-0019]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0019-scheduler-shape.md
//! [ADR-0020]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0020-cpu-trait-v2-context-switch.md

pub mod pinned;

use tyrne_hal::{ContextSwitch, Cpu, VirtAddr};

use crate::cap::{CapHandle, CapObject, CapRights, CapabilityTable};
use crate::ipc::{
    ipc_cancel_recv, ipc_recv, ipc_send, map_cap_resolution_error, IpcError, IpcQueues, Message,
    RecvOutcome, SendOutcome,
};
use crate::mm::AddressSpaceHandle;
use crate::obj::endpoint::EndpointArena;
use crate::obj::{EndpointHandle, TaskHandle, TASK_ARENA_CAPACITY};
use crate::syscall::user_access::UserAccessWindow;

// ─── SchedQueue ───────────────────────────────────────────────────────────────

/// Bounded FIFO queue of [`TaskHandle`]s, capacity `N`.
///
/// Capacity equals [`TASK_ARENA_CAPACITY`] so the queue can never be full
/// relative to the number of tasks that can exist.
pub struct SchedQueue<const N: usize> {
    buf: [Option<TaskHandle>; N],
    head: usize,
    len: usize,
}

impl<const N: usize> Default for SchedQueue<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SchedQueue<N> {
    /// Construct an empty queue.
    ///
    /// # Compile-time errors
    ///
    /// Build fails if `N == 0`. A zero-capacity queue is not a meaningful
    /// scheduler shape; the wrap arithmetic in [`Self::enqueue`] /
    /// [`Self::dequeue`] is allowed because the inline
    /// `const { assert!(N > 0, ...) }` here turns the violation into a hard
    /// build error rather than a runtime short-circuit. Mirrors the
    /// `N == 0` discipline applied in [`crate::obj::arena::Arena::new`].
    #[must_use]
    pub const fn new() -> Self {
        const { assert!(N > 0, "SchedQueue requires N > 0") };
        Self {
            buf: [None; N],
            head: 0,
            len: 0,
        }
    }

    /// Push `handle` to the back of the queue.
    ///
    /// # Errors
    ///
    /// Returns `Err(handle)` when the queue is full.
    pub fn enqueue(&mut self, handle: TaskHandle) -> Result<(), TaskHandle> {
        if self.len == N {
            return Err(handle);
        }
        // N is the queue capacity; head and len are both < N when not full.
        // wrapping_add followed by % N is safe: head < N, len < N, so their
        // sum fits in usize before the modulo.
        #[allow(
            clippy::arithmetic_side_effects,
            reason = "N > 0 enforced by caller; head < N and len < N"
        )]
        let tail = self.head.wrapping_add(self.len) % N;
        self.buf[tail] = Some(handle);
        self.len = self.len.wrapping_add(1);
        Ok(())
    }

    /// Pop the front handle from the queue, or `None` if empty.
    pub fn dequeue(&mut self) -> Option<TaskHandle> {
        if self.len == 0 {
            return None;
        }
        let handle = self.buf[self.head].take();
        // head wraps around N — N > 0 because len > 0.
        #[allow(
            clippy::arithmetic_side_effects,
            reason = "N > 0 because len > 0 (queue not empty)"
        )]
        {
            self.head = self.head.wrapping_add(1) % N;
        }
        self.len = self.len.wrapping_sub(1);
        handle
    }

    /// Number of handles currently in the queue.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// True when the queue contains no handles.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

// ─── TaskState ────────────────────────────────────────────────────────────────

/// Scheduling state of one task slot.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum TaskState {
    /// Slot is not occupied by a live task.
    Idle,
    /// Terminal registration. Its stack, slot, table and root stay reserved.
    Retired,
    /// Task is in the ready queue or currently running.
    Ready,
    /// Task is waiting for a message on an endpoint.
    Blocked {
        /// The endpoint the task is blocked on.
        on: EndpointHandle,
    },
}

// ─── SchedError ──────────────────────────────────────────────────────────────

/// Errors returned by scheduler operations.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum SchedError {
    /// No task is currently running; the operation requires a current task.
    NoCurrentTask,
    /// The registration conflicts with an occupied slot, table or user root.
    Occupied,
    /// Kernel tasks require the bootstrap root. A user binding must
    /// include a table and a nonempty private range.
    InvalidBinding,
    /// The ready queue is full.
    ///
    /// Produced at registration by [`Scheduler::add_task`] and
    /// [`Scheduler::add_user_task`] before initializing the task context.
    /// The bridge entry points
    /// ([`yield_now`] / [`ipc_send_and_yield`] / [`ipc_recv_and_yield`])
    /// never surface this: their re-enqueues are infallible by the
    /// no-double-enqueue invariant and route through
    /// [`Scheduler::enqueue_ready`], which `panic!`s on the impossible full
    /// case rather than returning a typed error.
    QueueFull,
    /// The kernel stack top is null or is not 16-byte aligned.
    InvalidKernelStack,
    /// The userspace stack top is zero or is not 16-byte aligned.
    InvalidUserStack,
    /// IPC operation failed.
    Ipc(IpcError),
    /// No dispatch candidate exists after the current task has just
    /// blocked. Three shapes resolve to this error:
    ///
    /// 1. The ready queue is empty AND no idle task is registered —
    ///    every task in the system is waiting on IPC and the
    ///    dispatcher's fallback slot ([`Scheduler::idle`]) is `None`.
    /// 2. The ready queue is empty AND the registered idle task **is
    ///    the calling task itself**. Idle is structurally the bottom
    ///    fallback per [ADR-0026], so dispatching to itself would
    ///    self-context-switch, violating the HAL requirement for
    ///    distinct outgoing and incoming slots.
    ///    [`ipc_recv_and_yield`] rejects this and rolls back instead.
    /// 3. Preemption / SMP edge cases (not v1).
    ///
    /// Per [ADR-0022] + [ADR-0026], registering a BSP idle task at
    /// boot via [`register_idle`] makes shape (1) unreachable in the
    /// v1 cooperative workload, and shape (2) requires the idle task
    /// itself to call a blocking primitive — which the v1 idle body
    /// does not do. The variant is preserved as a defensive return so
    /// the kernel never panics on a userspace-reachable condition.
    ///
    /// # Rollback scope
    ///
    /// When returned from [`ipc_recv_and_yield`], both the **scheduler**
    /// and **endpoint** state are restored to their pre-call shape:
    /// `s.current` is reset to the calling task,
    /// `s.task_states[current_idx]` is reset from `Blocked` back to
    /// `Ready`, the ready queue is left untouched, and the endpoint's
    /// `Idle → RecvWaiting` transition that Phase 1's `ipc_recv` made
    /// is reversed via [`ipc_cancel_recv`][crate::ipc::ipc_cancel_recv]
    /// per [ADR-0032]. The two halves of the rollback are atomic
    /// relative to the caller's observation; a subsequent
    /// `ipc_recv_and_yield` on the same endpoint from the same caller
    /// therefore observes a clean `Idle` slot and re-registers as
    /// `Pending`. Callers no longer need to destroy and re-create the
    /// endpoint to recover from a Deadlock return. With idle registered
    /// (the v1 expected configuration) the variant is structurally
    /// unreachable, but when preemption / SMP / multi-waiter shapes
    /// land, this symmetric rollback keeps the recovery path
    /// well-defined.
    ///
    /// [ADR-0022]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0022-idle-task-and-typed-scheduler-deadlock.md
    /// [ADR-0026]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0026-idle-dispatch-fallback.md
    /// [ADR-0032]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0032-endpoint-rollback-and-cancel-recv.md
    Deadlock,
}

impl From<IpcError> for SchedError {
    fn from(e: IpcError) -> Self {
        Self::Ipc(e)
    }
}

// ─── Scheduler ───────────────────────────────────────────────────────────────

/// Copied from one validated registration, consumed before the raw
/// switch. The BSP verifies both generations against its live arenas.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DispatchTarget {
    /// Selected registration, including its generation.
    pub task: TaskHandle,
    /// Address space bound to that registration.
    pub space: AddressSpaceHandle,
}

/// Cooperative, single-core scheduler.
///
/// Generic over `C: ContextSwitch + Cpu` — the BSP provides both the
/// interrupt-masking needed for safe context switches and the register-save
/// assembly.
pub struct Scheduler<C: ContextSwitch + Cpu> {
    ready: SchedQueue<TASK_ARENA_CAPACITY>,
    task_states: [TaskState; TASK_ARENA_CAPACITY],
    /// Stored handles, indexed by slot index, so the scheduler can find
    /// a `TaskHandle` when unblocking without re-querying the arena.
    task_handles: [Option<TaskHandle>; TASK_ARENA_CAPACITY],
    /// Live address-space identity for each registered task, including
    /// idle. Every handoff consumes the selected [`DispatchTarget`].
    /// Kernel tasks identify the bootstrap domain but run with the empty
    /// low root. User roots are private and pinned for the entire boot.
    task_address_space_handles: [Option<AddressSpaceHandle>; TASK_ARENA_CAPACITY],
    /// Per-task **capability-table** pointer, parallel to `task_handles`.
    /// Written by [`add_user_task`][Self::add_user_task]; read by the BSP
    /// `syscall_entry` (via [`current_user_table`][Self::current_user_table])
    /// so a syscall resolves capabilities in the **running EL0 task's own**
    /// table — gate #3 (T-026), the per-subject unforgeability of
    /// [ADR-0014][adr-0014]. A **raw `*mut`**: the table is owned by the BSP
    /// (a static), not the scheduler; the scheduler only records the binding,
    /// consistent with the [ADR-0021][adr-0021] raw-pointer bridge — no
    /// ownership transfer, and the momentary `&mut` the BSP materialises lives
    /// only across one `dispatch` call, never across a context switch. `None`
    /// for kernel-mode tasks ([`add_task`][Self::add_task]), which make no EL0
    /// syscall; a `None` lookup is the fail-closed signal (never an ambient
    /// table). The raw pointer makes `Scheduler` `!Send`/`!Sync`; it is only
    /// published in the BSP's checked primary slot and
    /// reached through the ADR-0021 `*mut Scheduler` bridge, so no `Send`/`Sync`
    /// bound is broken.
    ///
    /// [adr-0014]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0014-capability-representation.md
    /// [adr-0021]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0021-raw-pointer-scheduler-ipc-bridge.md
    task_cap_tables: [Option<*mut CapabilityTable>; TASK_ARENA_CAPACITY],
    /// Per-task user-access window `[entry_va, stack_top_va)`, parallel to
    /// `task_handles`. Written by [`add_user_task`][Self::add_user_task] from
    /// its `user_entry` / `user_sp` params; read by the BSP `syscall_entry`
    /// (via [`current_user_window`][Self::current_user_window]) as the cheap
    /// range first-gate the gate-#1 translate-based copy-user validates against
    /// ([ADR-0038][adr-0038]). `None` for kernel-mode tasks.
    ///
    /// [adr-0038]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0038-mmu-translate-and-user-access.md
    task_user_windows: [Option<UserAccessWindow>; TASK_ARENA_CAPACITY],
    current: Option<TaskHandle>,
    /// Idle-task fallback slot per [ADR-0026]. Written exclusively by
    /// [`register_idle`]; read by the dispatch sites
    /// ([`start_prelude`], [`yield_now`], [`ipc_recv_and_yield`]) when
    /// `ready.dequeue()` returns `None`. Idle's [`TaskHandle`] is **not**
    /// stored in [`Self::ready`] — that is the structural property
    /// ADR-0026 added to prevent idle from displacing real Ready tasks.
    /// Idle's saved [`ContextSwitch::TaskContext`] still lives in
    /// [`Self::contexts`] at the slot index `idle.slot().index()`, so
    /// dispatching idle is mechanically identical to dispatching any
    /// other task once the handle is selected.
    ///
    /// [ADR-0026]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0026-idle-dispatch-fallback.md
    idle: Option<TaskHandle>,
    /// Saved register contexts, one per task arena slot.
    ///
    /// Invariant: `contexts[i]` is valid for every slot `i` that has
    /// `task_states[i] != Idle` — either default-initialised by
    /// `C::TaskContext::default()` and then filled by `init_context`, or
    /// saved by a prior `context_switch`.
    ///
    /// Note: [`ContextSwitch::TaskContext`] is bound only by `Default + Send`;
    /// `Default` is not contractually all-zero. The QEMU BSP's
    /// `Aarch64TaskContext` derives an all-zero `Default` *and its
    /// `init_context` relies on that* (it writes only `lr`/`sp`, leaving the
    /// other callee-saved slots zero), so a second BSP whose
    /// `TaskContext::default()` left garbage in those slots would have its
    /// first restore load that garbage. That coupling lives on the BSP side
    /// (X4c-013); the scheduler only requires "valid after `init_context`".
    contexts: [C::TaskContext; TASK_ARENA_CAPACITY],
}

impl<C: ContextSwitch + Cpu> Default for Scheduler<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: ContextSwitch + Cpu> Scheduler<C> {
    /// Construct an empty scheduler with all contexts default-initialised
    /// (via `C::TaskContext::default()`; see the `contexts` field doc for why
    /// "default" is stated rather than "zero").
    #[must_use]
    pub fn new() -> Self {
        Self {
            ready: SchedQueue::new(),
            task_states: [TaskState::Idle; TASK_ARENA_CAPACITY],
            task_handles: [None; TASK_ARENA_CAPACITY],
            task_address_space_handles: [None; TASK_ARENA_CAPACITY],
            task_cap_tables: [None; TASK_ARENA_CAPACITY],
            task_user_windows: [None; TASK_ARENA_CAPACITY],
            current: None,
            idle: None,
            contexts: core::array::from_fn(|_| C::TaskContext::default()),
        }
    }

    /// Check the initial local bank before publishing CPU readiness.
    #[must_use]
    pub fn before_dispatch(&self, populated: bool) -> bool {
        self.current.is_none()
            && self.idle.is_some() == populated
            && self.ready.is_empty() != populated
            && self.task_handles.iter().any(Option::is_some) == populated
    }

    fn live_index(&self, handle: TaskHandle) -> Option<usize> {
        let idx = handle.slot().index() as usize;
        (self.task_handles.get(idx) == Some(&Some(handle))
            && self.task_states[idx] == TaskState::Ready
            && self.task_address_space_handles[idx].is_some())
        .then_some(idx)
    }

    #[allow(clippy::expect_used, reason = "a stale context cannot be dispatched")]
    fn dispatch_index(&self, handle: TaskHandle) -> usize {
        self.live_index(handle).expect("stale scheduler context")
    }

    #[allow(
        clippy::expect_used,
        reason = "dispatch_index verified this registration"
    )]
    fn target(&self, idx: usize) -> DispatchTarget {
        DispatchTarget {
            task: self.task_handles[idx].expect("missing selected task"),
            space: self.task_address_space_handles[idx].expect("missing selected address space"),
        }
    }

    fn has_live_caller(&self) -> bool {
        self.current.and_then(|h| self.live_index(h)).is_some()
    }

    /// Check the active registration against the arena, including generation
    /// and the AS established at task creation. The caller keeps both pinned.
    #[must_use]
    pub fn execution(
        &self,
        tasks: &crate::obj::TaskArena,
    ) -> Option<(TaskHandle, AddressSpaceHandle)> {
        let handle = self.current?;
        let idx = self.live_index(handle)?;
        let space = self.task_address_space_handles[idx]?;
        (crate::obj::task::get_task(tasks, handle)?.address_space_handle() == space)
            .then_some((handle, space))
    }

    #[allow(
        clippy::expect_used,
        reason = "exit requires a live, registered caller"
    )]
    fn retire_current(&mut self) {
        let handle = self.current.take().expect("exit without a current task");
        let idx = self.dispatch_index(handle);
        assert_ne!(self.idle, Some(handle), "idle cannot exit");
        self.task_states[idx] = TaskState::Retired;
        self.task_user_windows[idx] = None;
        // Keep handle, table identity and AS reserved. Only live_index
        // grants access to these retained slots.
    }

    /// Register a new task and enqueue it as ready.
    ///
    /// Initialises the task's context so that the first restore begins
    /// executing `entry` with `stack_top` as the initial stack pointer.
    ///
    /// # Errors
    ///
    /// [`SchedError::QueueFull`] if the ready queue is already at capacity
    /// (cannot happen when `TASK_ARENA_CAPACITY` slots exist and only one
    /// task occupies each slot). This leaves the context and registration
    /// unchanged. [`SchedError::InvalidBinding`] rejects a non-bootstrap
    /// address space. [`SchedError::Occupied`] rejects an invalid or
    /// already reserved slot before the context is touched.
    ///
    /// # Safety
    ///
    /// For inputs passing these checks register a live handle in a free slot,
    /// distinct from the idle slot. Keep that handle and generation
    /// live and its slot exclusive for the full registration lifetime,
    /// including any time the task is blocked. This method relies on the
    /// caller for slot ownership and generation validity.
    ///
    /// `stack_top` must satisfy [`ContextSwitch::init_context`]'s contract:
    /// 16-byte aligned, at least 512 bytes of backing memory, valid for the
    /// task's entire lifetime.
    pub unsafe fn add_task(
        &mut self,
        cpu: &C,
        handle: TaskHandle,
        address_space_handle: AddressSpaceHandle,
        entry: fn() -> !,
        stack_top: *mut u8,
    ) -> Result<(), SchedError> {
        // As in add_user_task, check capacity before writing any state.
        // The exclusive borrow keeps the check valid until enqueue.
        if self.ready.len() == TASK_ARENA_CAPACITY {
            return Err(SchedError::QueueFull);
        }
        let idx = handle.slot().index() as usize;
        if address_space_handle != crate::mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE {
            return Err(SchedError::InvalidBinding);
        }
        if self.task_handles.get(idx) != Some(&None) {
            return Err(SchedError::Occupied);
        }
        // SAFETY: caller guarantees stack_top validity per the # Safety doc.
        // Forwarding to the BSP's init_context which writes lr and sp into
        // the context slot at `idx`. Audit: UNSAFE-2026-0009.
        unsafe {
            cpu.init_context(&mut self.contexts[idx], entry, stack_top);
        }
        // Publish the task after its context is initialized.
        self.ready
            .enqueue(handle)
            .map_err(|_| SchedError::QueueFull)?;
        self.task_states[idx] = TaskState::Ready;
        self.task_handles[idx] = Some(handle);
        self.task_address_space_handles[idx] = Some(address_space_handle);
        Ok(())
    }

    /// Register a new **userspace (EL0)** task and enqueue it as ready.
    ///
    /// Like [`add_task`][Self::add_task], but seeds the task's context for an
    /// EL0 first entry via [`ContextSwitch::init_user_context`]: on first
    /// dispatch the task drops to EL0 at `user_entry` with `user_sp`, running
    /// the kernel side of any later trap on the `kernel_stack_top` kernel stack
    /// (its `SP_EL1`). The enter-EL0 trampoline runs exactly once; subsequent
    /// resumes are ordinary cooperative switches. See [ADR-0037].
    ///
    /// # Errors
    ///
    /// - [`SchedError::InvalidKernelStack`] for a null or misaligned kernel stack.
    /// - [`SchedError::InvalidUserStack`] for a zero or misaligned user stack.
    /// - [`SchedError::QueueFull`] if the ready queue is at capacity.
    ///
    /// - [`SchedError::Occupied`] for an occupied slot or any prior user registration.
    /// - [`SchedError::InvalidBinding`] for a missing table or invalid user range.
    ///
    /// These errors leave the context and registration untouched.
    ///
    /// # Safety
    ///
    /// Inputs rejected by the preflight above need no backing. The method
    /// checks scalar values and pointer identities without dereferencing
    /// the supplied pointers. For inputs that pass preflight, the caller
    /// must establish live, exclusive ownership of the task slot and
    /// generation before calling and retain it while blocked.
    ///
    /// For such inputs,
    /// `user_entry`, `user_sp` and `kernel_stack_top` must satisfy
    /// [`ContextSwitch::init_user_context`]'s contract. The kernel stack
    /// must be valid for the task's lifetime. The entry must be executable
    /// from EL0 and the user stack valid and EL0-accessible in
    /// `address_space_handle`'s address space before first dispatch. That
    /// address space must be active at first dispatch, with its `TTBR0_EL1`
    /// installed and `EPD0` cleared. The entry trampoline installs no
    /// `TTBR0` of its own.
    ///
    /// The cooperative profile admits a single user context for this
    /// scheduler's lifetime. Its complete kernel stack must be disjoint
    /// from every other retained allocation, including kernel task stacks.
    /// No address in it may be reused while a saved frame can resume.
    /// For accepted inputs the caller must verify the live Task/AS pair,
    /// including uniqueness of the physical root, and retain those bindings.
    /// A mapped executable page at VA zero is valid.
    ///
    /// If registration succeeds, `cap_table` must identify a [`CapabilityTable`] that
    /// outlives the task and is not aliased by a live `&mut` across any
    /// context switch (the [ADR-0021][adr-0021] raw-pointer-bridge discipline):
    /// the scheduler only **records** it (a binding for `syscall_entry` to
    /// resolve the task's own capabilities through, gate #3 / T-026); the BSP
    /// materialises a momentary `&mut` to it only across one `dispatch` call.
    /// It is **not** dereferenced here.
    ///
    /// [ADR-0037]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0037-el0-entry-context.md
    /// [adr-0021]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0021-raw-pointer-scheduler-ipc-bridge.md
    #[allow(
        clippy::too_many_arguments,
        reason = "EL0 task registration genuinely needs these distinct inputs \
                  (handle, AS, user entry/SP, kernel SP_EL1, cap-table binding); \
                  bundling into a struct would only relocate the same fields"
    )]
    pub unsafe fn add_user_task(
        &mut self,
        cpu: &C,
        handle: TaskHandle,
        address_space_handle: AddressSpaceHandle,
        user_entry: usize,
        user_sp: usize,
        kernel_stack_top: *mut u8,
        cap_table: *mut CapabilityTable,
    ) -> Result<(), SchedError> {
        let idx = handle.slot().index() as usize;
        // SP_EL1 must accept the first trap frame. SP_EL0 must meet
        // AAPCS64 alignment before the user task can execute.
        if kernel_stack_top.is_null() || !kernel_stack_top.addr().is_multiple_of(16) {
            return Err(SchedError::InvalidKernelStack);
        }
        if user_sp == 0 || !user_sp.is_multiple_of(16) {
            return Err(SchedError::InvalidUserStack);
        }
        // Check capacity without publishing a task before its context is
        // initialized. This exclusive registration cannot race with another
        // enqueue between this check and publication below.
        if self.ready.len() == TASK_ARENA_CAPACITY {
            return Err(SchedError::QueueFull);
        }
        if cap_table.is_null()
            || user_entry >= user_sp
            || !user_entry.is_multiple_of(4)
            || address_space_handle == crate::mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE
        {
            return Err(SchedError::InvalidBinding);
        }
        if self.task_handles.get(idx) != Some(&None)
            || self.task_cap_tables.iter().any(Option::is_some)
            || self
                .task_address_space_handles
                .contains(&Some(address_space_handle))
        {
            return Err(SchedError::Occupied);
        }
        // SAFETY: the checks establish both stack tops' geometry. The caller
        // guarantees backing, reachability and lifetime per the # Safety doc.
        // Forwarding to the BSP's init_user_context, which seeds the context's
        // x19/x20/lr/sp so the first cooperative restore lands in the enter_el0
        // `ERET` trampoline. Audit: UNSAFE-2026-0032.
        unsafe {
            cpu.init_user_context(
                &mut self.contexts[idx],
                VirtAddr(user_entry),
                VirtAddr(user_sp),
                VirtAddr(kernel_stack_top as usize),
            );
        }
        self.ready
            .enqueue(handle)
            .map_err(|_| SchedError::QueueFull)?;
        self.task_states[idx] = TaskState::Ready;
        self.task_handles[idx] = Some(handle);
        self.task_address_space_handles[idx] = Some(address_space_handle);
        // Gate #3 (T-026): record the task's capability-table binding + its
        // user-access window so `syscall_entry` resolves the *running* task's
        // own caps + bounds its buffers per task. The window is the contiguous
        // image+stack span `[entry_va, stack_top_va) = [user_entry, user_sp)`;
        // Identity only. The owner lends the actual table per dispatch.
        self.task_cap_tables[idx] = Some(cap_table);
        self.task_user_windows[idx] = Some(UserAccessWindow::new(
            VirtAddr(user_entry),
            user_sp.saturating_sub(user_entry),
        ));
        Ok(())
    }

    /// The running task's capability-table pointer (gate #3), or `None` if
    /// there is no current task or it has no bound table (a kernel-mode task).
    ///
    /// The BSP `syscall_entry` resolves a syscall's capabilities in **this**
    /// table; a `None` is the **fail-closed** signal — the caller must dispatch
    /// against an empty table (every lookup → `InvalidHandle`) or short-circuit,
    /// never fall back to an ambient table ([ADR-0014][adr-0014] per-subject
    /// unforgeability). The returned pointer is an opaque identity. The caller
    /// borrows the matching table from its owner for one dispatch.
    ///
    /// [adr-0014]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0014-capability-representation.md
    #[must_use]
    pub fn current_user_table(&self) -> Option<*mut CapabilityTable> {
        let idx = self.live_index(self.current?)?;
        self.task_cap_tables[idx]
    }

    /// The running task's [`AddressSpaceHandle`] — the translation regime the
    /// gate-#1 per-page `Mmu::translate` resolves user pointers through. `None`
    /// when there is no current task or the slot is unregistered.
    #[must_use]
    pub fn current_address_space_handle(&self) -> Option<AddressSpaceHandle> {
        let idx = self.live_index(self.current?)?;
        self.task_address_space_handles[idx]
    }

    /// The running task's [`UserAccessWindow`] (the cheap range first-gate),
    /// or `None` if there is no current task or it has no bound window.
    #[must_use]
    pub fn current_user_window(&self) -> Option<UserAccessWindow> {
        let idx = self.live_index(self.current?)?;
        self.task_user_windows[idx]
    }

    // ── Private helpers ───────────────────────────────────────────────────────

    /// Resolve a capability handle to an [`EndpointHandle`].
    #[inline]
    fn resolve_ep_cap(
        caller_table: &CapabilityTable,
        ep_cap: CapHandle,
    ) -> Result<EndpointHandle, SchedError> {
        // The operation-specific rights checks live inside IPC.
        caller_table
            .resolve_typed(
                ep_cap,
                |object| match object {
                    CapObject::Endpoint(handle) => Some(handle),
                    _ => None,
                },
                CapRights::empty(),
            )
            .map_err(|error| SchedError::Ipc(map_cap_resolution_error(error)))
    }

    /// Enqueue `handle` onto the ready queue, treating a full queue as an
    /// unreachable invariant violation rather than a recoverable error.
    ///
    /// This centralises the "infallible enqueue" pattern shared by the two
    /// bridge paths that re-enqueue a task they have just removed from the
    /// running slot ([`unblock_receiver_on`] when waking a receiver, and
    /// [`yield_now`] when re-enqueueing the yielding task). In both cases the
    /// load-bearing invariant is the same: the ready-queue capacity equals
    /// [`TASK_ARENA_CAPACITY`], and the task being enqueued is **not already
    /// in the ready queue** (it was the running task, or it was `Blocked`), so
    /// at most `TASK_ARENA_CAPACITY - 1` other tasks are queued and a free slot
    /// always exists. A full queue here is therefore a kernel-programming-error,
    /// handled by `panic!` exactly as the two original call sites did — this is
    /// a behaviour-preserving centralisation, not a semantic change.
    ///
    /// Distinct from [`add_task`]'s enqueue, which runs **before** dispatch and
    /// is *not* invariant-guaranteed (a BSP can register more tasks than fit);
    /// that path maps the failure to a typed [`SchedError::QueueFull`] and is
    /// deliberately left as-is.
    ///
    /// FORWARD: a future preemption / multi-waiter / SMP change can violate the
    /// no-double-enqueue invariant this panic rests on (e.g. re-enqueueing a
    /// preempted task that is still queued, or waking several waiters at once).
    /// Such a change must revisit this helper and the [`unblock_receiver_on`]
    /// O(N) scan together — and should prefer an endpoint-indexed waiter list
    /// over widening the linear scan.
    #[allow(
        clippy::panic,
        reason = "ready-queue capacity equals task-arena capacity; the enqueued \
                  task is not already in the ready queue, so at least one free \
                  slot always exists — a full queue here is a kernel-programming \
                  error, not a recoverable condition (see fn doc)"
    )]
    fn enqueue_ready(&mut self, handle: TaskHandle) {
        let Ok(()) = self.ready.enqueue(handle) else {
            panic!("scheduler invariant: ready queue full on infallible enqueue");
        };
    }

    /// Scan `task_states` for a task blocked on `ep` and re-enqueue it.
    ///
    /// **Single-waiter semantics.** Only the first blocked task found is
    /// woken; subsequent blocked tasks (if any) remain blocked. In A5 at
    /// most one task waits per endpoint at a time (ADR-0019), so this is
    /// correct. Multi-waiter wake-up is deferred to a future ADR.
    ///
    /// O(N) scan over all [`TASK_ARENA_CAPACITY`] slots — bounded and
    /// acceptable at `N ≤ 16` (ADR-0019). It runs on the IPC send hot path
    /// ([`ipc_send_and_yield`] → `unblock_receiver_on`), so it is the
    /// scheduler's per-delivered-message cost. FORWARD: when
    /// `TASK_ARENA_CAPACITY` grows or multi-waiter endpoints land, prefer an
    /// endpoint-indexed waiter list over widening this scan (see
    /// [`enqueue_ready`]'s forward note, which the same future change must
    /// revisit in lockstep).
    fn unblock_receiver_on(&mut self, ep: EndpointHandle) {
        for idx in 0..TASK_ARENA_CAPACITY {
            if let TaskState::Blocked { on } = self.task_states[idx] {
                if on == ep {
                    // A `Blocked` slot is always occupied, so `task_handles[idx]`
                    // is `Some` by the add_task / register_idle write-together
                    // invariant. The `if let` is defensive; assert the invariant
                    // loudly in debug to match this file's loud-on-violation style.
                    debug_assert!(
                        self.task_handles[idx].is_some(),
                        "scheduler invariant: a Blocked slot must have a stored TaskHandle"
                    );
                    if let Some(handle) = self.task_handles[idx] {
                        self.task_states[idx] = TaskState::Ready;
                        self.enqueue_ready(handle);
                        return;
                    }
                }
            }
        }
    }
}

// ─── Raw-pointer bridge (ADR-0021) ────────────────────────────────────────────
//
// The three entry points below replace the former `&mut self` methods
// `Scheduler::yield_now`, `Scheduler::ipc_send_and_yield`, and
// `Scheduler::ipc_recv_and_yield`. They take `*mut Scheduler<C>` plus raw
// pointers to any external shared state (arenas, queues, capability tables)
// so that *no* `&mut` reference to any of those referents is alive across
// `cpu.context_switch`. Momentary `&mut` references are materialised only
// inside narrow inner `unsafe` blocks that end strictly before a switch or
// begin strictly after a switch returns. See [ADR-0021] for the full
// contract and the reasoning.
//
// # Shared safety contract
//
// Every function in this block has the same caller-facing contract. Stating
// it once here and referring to it from each function keeps each body focused
// on its own logic.
//
// - **Pointer validity.** Every `*mut T` pointer passed in must be non-null,
//   properly aligned for `T`, and point at a valid, exclusively-owned `T`.
//   "Exclusively-owned" here follows v1's single-core cooperative invariant:
//   no two tasks ever run simultaneously, so at any given instant only one
//   task is executing and thus only one dereference site is live. When a task
//   is suspended mid-bridge, its stack frame holds only raw pointers (never a
//   `&mut`), so the other task is free to re-derive its own raw pointers
//   from the same `UnsafeCell` interiors with no aliasing hazard.
// - **Non-aliasing across the switch.** No `&mut` reference to `Scheduler<C>`,
//   `EndpointArena`, `IpcQueues`, or `CapabilityTable` may be alive across
//   `cpu.context_switch`. Each bridge function honours this by confining
//   `&mut` materialisation to an inner `unsafe` block that ends before the
//   switch call site. This is a **global** invariant: when a task is
//   suspended mid-bridge, no other kernel path may hold a `&mut` to the
//   same referent. The single-core cooperative model satisfies this because
//   the only concurrent "path" is the task that just resumed via
//   `cpu.context_switch`, and its own bridge call re-derives raw pointers
//   from the same `UnsafeCell` interiors without ever materialising an
//   overlapping `&mut`.
// - **Distinct task indices.** The raw projection of
//   `(*sched).contexts[current_idx]` vs `contexts[next_idx]` is sound because
//   the scheduler never enqueues the running task twice; the two indices are
//   therefore distinct, as already audited under UNSAFE-2026-0008.
// - **Interrupts disabled.** Mask before activation. Only a saved value
//   lives across a returning switch. The same task restores it on the same
//   CPU. First dispatch abandons the boot context with interrupts masked.
//   No exclusion or borrow guard is held during a switch.
//
// # Rejected safer alternatives
//
// The `unsafe fn` + `*mut` signatures across every bridge entry point are
// load-bearing — not chosen for convenience. Each safer alternative was
// considered and rejected in [ADR-0021]; the short form is:
//
// - **`&mut self` + `&mut` parameters (the previous shape).** Reintroduces
//   the exact aliasing hazard [UNSAFE-2026-0012] describes: the `&mut
//   Scheduler` produced at the caller site (`SCHED.assume_init_mut()`)
//   lives for the full method call, which spans `cpu.context_switch`; when
//   the other task resumes and re-derives its own `&mut Scheduler` from
//   the same `UnsafeCell`, two live `&mut` references to the same
//   referent exist. This is UB under Rust's strict aliasing model
//   regardless of whether the accesses actually overlap at runtime.
// - **`Mutex<Scheduler>` / `RwLock` around the shared state.** Requires a
//   spin implementation that itself uses `unsafe` (so the unsafety
//   relocates rather than disappears); the lock must be held across
//   `cpu.context_switch`, which in preemptive / SMP futures blocks the
//   resuming task's reacquisition of the same lock and deadlocks. Per
//   ADR-0021 *Consequences*, raw pointers wrap cleanly in per-CPU locks
//   when Phase C lands; `&mut` receivers do not.
// - **Scheduler owns the arenas (ADR-0021 Option B).** Collapses the
//   `kernel::cap` / `kernel::obj` / `kernel::ipc` / `kernel::sched`
//   layering into a scheduler-owned god-object and still needs the
//   raw-pointer receiver fix on `self` to close the aliasing — strict
//   superset of this shape for no incremental benefit at v1 scale.
// - **Continuation-passing style (ADR-0021 Option C).** Closure captures
//   reintroduce the same `&mut` aliasing via capture environments;
//   `Box<dyn FnOnce>` requires an allocator we do not have.
//
// Every per-block `// SAFETY:` comment in this section relies on this
// shared rationale for the "why not safer Rust" half of its justification,
// alongside the block-local invariants it states inline.
//
// [ADR-0021]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0021-raw-pointer-scheduler-ipc-bridge.md
// [UNSAFE-2026-0012]: https://github.com/HodeTech/Tyrne/blob/main/docs/audits/unsafe-log.md

/// Register the BSP-owned idle task in the dispatcher's fallback slot.
///
/// Per [ADR-0026], idle lives in [`Scheduler::idle`] and is dispatched
/// **only** when [`Scheduler::ready`] is empty. The handle is *not*
/// enqueued — that is the structural property ADR-0026 introduced to
/// prevent idle from displacing real Ready tasks (the regression the
/// 2026-05-06 QEMU smoke surfaced).
///
/// Like [`Scheduler::add_task`], this initialises the task's saved
/// [`ContextSwitch::TaskContext`] so the first restore begins executing
/// `entry` with `stack_top` as the initial stack pointer. The slot's
/// [`TaskState`] is set to [`TaskState::Ready`] — when idle is the
/// dispatched task, `current` references it like any other; when idle
/// sits in the fallback slot waiting, the `Ready` state simply means
/// "available for dispatch" (idle is never `Blocked`, never goes back to
/// `Idle` once registered).
///
/// # Panics
///
/// Panics unconditionally (in **both** debug and release builds) if
/// the address space is not the bootstrap root or [`Scheduler::idle`] was already set. Calling `register_idle` more than
/// once is a kernel programming error — silently overwriting the slot
/// would break the single-idle invariant ADR-0026 relies on (the
/// previously-registered idle's `TaskContext` is still in
/// [`Scheduler::contexts`] and could be re-entered if the dispatcher
/// happened to pick its slot index again). The `assert!` is unconditional
/// rather than `debug_assert!` so the violation surfaces loudly even in
/// production builds.
///
/// # Safety
///
/// `sched` must satisfy the Shared safety contract above (Pointer
/// validity, exclusive ownership, no aliased `&mut Scheduler<C>`). The
/// `&mut Scheduler<C>` materialised inside this function lives only for
/// the body and is dropped before return, so the caller can take a fresh
/// momentary `&mut` afterwards without violating the non-aliasing rule.
/// `handle` must name a live task in a slot unused by any other registration
/// in this scheduler, including blocked tasks. Keep its generation live and
/// slot exclusive for as long as the scheduler retains the idle registration.
/// The single-idle check does not validate arena generation or slot ownership.
///
/// `stack_top` must satisfy [`ContextSwitch::init_context`]'s contract:
/// 16-byte aligned, at least 512 bytes of backing memory, valid for the
/// idle task's entire lifetime.
///
/// [ADR-0026]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0026-idle-dispatch-fallback.md
pub unsafe fn register_idle<C: ContextSwitch + Cpu>(
    sched: *mut Scheduler<C>,
    cpu: &C,
    handle: TaskHandle,
    address_space_handle: AddressSpaceHandle,
    entry: fn() -> !,
    stack_top: *mut u8,
) {
    debug_assert!(!sched.is_null(), "register_idle requires a scheduler");
    assert_eq!(
        address_space_handle,
        crate::mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE
    );
    // SAFETY: caller satisfies the Shared safety contract for `sched`; the
    // `&mut` is contained to this block and dropped before return.
    // Rejected alternatives match `add_task`'s shape (`&mut self` on the
    // bridge reintroduces UNSAFE-2026-0012; ADR-0021 Option B is a strict
    // superset). Audit: UNSAFE-2026-0014.
    let s = unsafe { &mut *sched };

    // Unconditional `assert!` (not `debug_assert!`) so a duplicate
    // registration cannot silently overwrite `s.idle` in release builds —
    // ADR-0026's single-idle invariant is load-bearing.
    #[allow(
        clippy::panic,
        reason = "duplicate register_idle is a kernel programming error \
                  (boot-time discipline; never recoverable at runtime)"
    )]
    {
        assert!(
            s.idle.is_none(),
            "register_idle called twice — idle slot is set-once by boot-time discipline"
        );
    }

    let idx = handle.slot().index() as usize;
    assert!(
        s.task_handles.get(idx) == Some(&None)
            && !s
                .task_cap_tables
                .iter()
                .zip(&s.task_address_space_handles)
                .any(|(t, a)| t.is_some() && *a == Some(address_space_handle)),
        "idle conflicts with an occupied slot or user root"
    );

    // SAFETY: caller guarantees `stack_top` validity per the # Safety doc.
    // Forwarding to the BSP's `init_context` which writes lr and sp into
    // the context slot at `idx`. Audit: UNSAFE-2026-0009.
    unsafe {
        cpu.init_context(&mut s.contexts[idx], entry, stack_top);
    }

    s.task_states[idx] = TaskState::Ready;
    s.task_handles[idx] = Some(handle);
    s.task_address_space_handles[idx] = Some(address_space_handle);
    s.idle = Some(handle);
}

/// Select the next task for [`start`] or [`task_exit_current`].
///
/// This Rust half can run in a host test. A caller uses the returned
/// context index in [`run_dispatched`] for its architecture-specific switch.
/// After the call, the scheduler reflects:
///
/// - the head of `(*sched).ready` has been dequeued if one was present,
/// - `(*sched).task_states[<returned index>]` is `TaskState::Ready`,
/// - `(*sched).current` holds the selected ready or idle handle.
///
/// # Panics
///
/// Panics if the ready queue is empty and [`Scheduler::idle`] is `None`.
/// A BSP can start with only a registered idle task, which also provides
/// a fallback if the last runnable task exits.
///
/// # Safety
///
/// `sched` must satisfy the Shared safety contract above (Pointer
/// validity, exclusive ownership, no aliased `&mut Scheduler<C>`). The
/// `&mut Scheduler<C>` materialised inside this function lives only for
/// the body and is dropped before return, so callers can take a fresh
/// momentary borrow for dispatch.
unsafe fn start_prelude<C: ContextSwitch + Cpu>(sched: *mut Scheduler<C>) -> usize {
    debug_assert!(!sched.is_null(), "dispatch requires a scheduler");
    // SAFETY: caller satisfies the Shared safety contract; the `&mut` is
    // contained to this block. Rejected alternatives match `start`'s
    // original block (`&mut self` reintroduces UNSAFE-2026-0012; ADR-0021
    // Option B is a strict superset; a mutex relocates the unsafety).
    // Audit: UNSAFE-2026-0014.
    let s = unsafe { &mut *sched };

    // ADR-0026 selects the head of the ready queue and falls back to idle.
    #[allow(
        clippy::panic,
        reason = "initial dispatch and exit dispatch both require a ready or idle task"
    )]
    let next_handle = match s.ready.dequeue() {
        Some(h) => h,
        None => match s.idle {
            Some(idle_h) => idle_h,
            None => panic!("scheduler dispatch called with empty ready queue and no idle task"),
        },
    };
    let next_idx = s.dispatch_index(next_handle);
    s.task_states[next_idx] = TaskState::Ready;
    s.current = Some(next_handle);
    next_idx
}

/// Start the scheduler by switching to the first ready task.
///
/// Dequeues the head of the ready queue and restores its saved context,
/// abandoning the bootstrap stack frame. Intended to be called exactly once
/// from `kernel_main` after tasks have been added. Does not return.
///
/// # IRQ state on task entry
///
/// First dispatch masks interrupts before activation. The boot context
/// never resumes. A fresh EL1 context inherits the mask, while the EL0
/// trampoline sets its return PSTATE separately. A suspended task restores
/// its own saved mask on return, always on the same CPU under ADR-0050.
/// The C2 QEMU boot keeps DAIF masked throughout admission.
///
/// The HAL defines `IrqState(0)` as enabled. This bridge never synthesizes
/// that token for fresh tasks. Cooperative QEMU tasks and idle keep the
/// inherited masks because these vectors have no returning IRQ handler.
///
/// # Panics
///
/// Panics if no task **and** no idle has been registered — see
/// [`start_prelude`]'s `# Panics` for the exact contract. Per ADR-0026 the
/// dispatcher's `s.ready.dequeue().or(s.idle)` chain falls back to idle when
/// the ready queue is empty, so registering only [`register_idle`] (and no
/// `add_task`) is enough to avoid the panic.
///
/// # Safety
///
/// See the "Shared safety contract" above. `sched` must satisfy *Pointer
/// validity* and must not alias any live `&mut Scheduler<C>`. Because the
/// bootstrap frame is abandoned, this function also honours the "no `&mut`
/// across the switch" rule — the throwaway context is constructed on a
/// stack frame that `cpu.context_switch` never returns to.
pub unsafe fn start<C: ContextSwitch + Cpu>(
    sched: *mut Scheduler<C>,
    cpu: &C,
    activate_address_space: impl FnOnce(DispatchTarget),
) -> ! {
    // The outgoing frame is abandoned. Mask before any state change.
    let _abandoned = cpu.disable_irqs();
    // SAFETY: caller satisfies the Shared safety contract for `sched`.
    // `start_prelude` materialises a momentary `&mut Scheduler<C>` inside
    // its own block and drops it before returning, so no `&mut` is alive
    // across the `cpu.context_switch` below. Audit: UNSAFE-2026-0014.
    let next_idx = unsafe { start_prelude(sched) };

    // SAFETY: `start_prelude`'s momentary `&mut Scheduler<C>` has dropped; the
    // shared dispatch tail takes no `&mut Scheduler<C>` across the switch and
    // abandons this (bootstrap) frame, never returning. Audit: UNSAFE-2026-0008
    // + UNSAFE-2026-0014.
    unsafe { run_dispatched(sched, cpu, activate_address_space, next_idx) }
}

/// Terminate the **current** task and dispatch the next ready task (or idle) —
/// the `task_exit` syscall's effect (T-028). Like [`start`] it selects the next
/// task via [`start_prelude`] (which overwrites `current`, dropping the exiting
/// task — it is not re-enqueued) and switches to it via the shared
/// [`run_dispatched`] tail, **abandoning the caller's frame** (the exiting EL0
/// task's syscall-handler frame) — it never returns to the exiting task.
///
/// The exiting task's slot, address space, and capability table are **not**
/// reclaimed in v1 (no resource-freeing) — the deferred object-lifecycle gap
/// tracked as [T-024 §SEC-T024-01]; the task simply stops being scheduled
/// (never queued, idle or current again). Its registration is Retired.
/// ADR-0051 reserves its slot, table identity, stack, AS and arena object
/// until the end of the boot. No waiter or queue may name a retired task.
///
/// # Safety
///
/// Identical to [`start`]: `sched` must satisfy the Shared safety contract
/// (pointer validity, no aliased live `&mut Scheduler<C>`). The caller's frame
/// is abandoned, so the "no `&mut` across the switch" rule holds (the throwaway
/// context is never restored). Called from the BSP `syscall_entry` on a
/// `SyscallEffect::Terminate`, where `current` is the exiting EL0 task.
///
/// [T-024 §SEC-T024-01]: https://github.com/HodeTech/Tyrne/blob/main/docs/analysis/tasks/phase-b/T-024-task-create-from-image.md
pub unsafe fn task_exit_current<C: ContextSwitch + Cpu>(
    sched: *mut Scheduler<C>,
    cpu: &C,
    activate_address_space: impl FnOnce(DispatchTarget),
) -> ! {
    // The outgoing frame is abandoned. Mask before any state change.
    let _abandoned = cpu.disable_irqs();
    // SAFETY: This is the same masked exclusive handoff as start_prelude.
    // Retire in a separate statement before selecting another context.
    // A safe receiver on this bridge would span the raw transfer (ADR-0021).
    // No scheduler borrow crosses the switch. Audit: UNSAFE-2026-0014.
    unsafe { (*sched).retire_current() };
    // SAFETY: caller satisfies the Shared safety contract. `start_prelude`
    // selects the next task (dequeue ready / fall back to idle) and sets it
    // `current`, overwriting the exiting task — its momentary `&mut` drops
    // before `run_dispatched`. Audit: UNSAFE-2026-0014.
    let next_idx = unsafe { start_prelude(sched) };

    // SAFETY: as in `start` — the dispatch tail abandons this frame (the exiting
    // task's syscall-handler frame) and never returns; no `&mut Scheduler<C>` is
    // live across the switch. Audit: UNSAFE-2026-0008 + UNSAFE-2026-0014.
    unsafe { run_dispatched(sched, cpu, activate_address_space, next_idx) }
}

/// Shared dispatch tail for [`start`] (initial dispatch) and
/// [`task_exit_current`] (terminate + dispatch): activate the selected task's
/// address space **with IRQs masked**, then `context_switch` into it,
/// **abandoning the caller's (throwaway) frame**. Never returns.
///
/// `next_idx` is the slot the caller's `start_prelude` selected and set
/// `current` to.
///
/// # Safety
///
/// `sched` must satisfy the Shared safety contract and hold no aliased live
/// `&mut Scheduler<C>` (the caller drops `start_prelude`'s borrow first). The
/// caller's frame is never resumed, so the throwaway context honours the
/// "no `&mut` across the switch" rule.
unsafe fn run_dispatched<C: ContextSwitch + Cpu>(
    sched: *mut Scheduler<C>,
    cpu: &C,
    activate_address_space: impl FnOnce(DispatchTarget),
    next_idx: usize,
) -> ! {
    // SAFETY: the read happens after `start_prelude`'s `&mut Scheduler` borrow
    // has dropped. ADR-0021 excludes a receiver spanning the transfer. No
    // `&mut Scheduler<C>` is alive at this point. Audit: UNSAFE-2026-0014.
    let target = unsafe { (*sched).target(next_idx) };

    let mut throwaway = <C::TaskContext as Default>::default();
    // The immutable handoff is consumed before touching the raw slots.
    // Initial selection and terminal exit always validate the next root.
    activate_address_space(target);

    // SAFETY: `next_idx` is in range (written by `add_task` / `add_user_task`);
    // interrupts are masked by `disable_irqs`; the throwaway current context lives
    // on the abandoned caller stack frame and is never restored. No `&mut
    // Scheduler<C>` is live — the context pointer is derived from the raw
    // `sched` pointer. Rejected alternatives: the context-switch primitive is
    // register-save assembly; no safe-Rust abstraction can express it (see
    // UNSAFE-2026-0008's audit entry). Project the incoming slot without
    // borrowing the array or its elements. Audit: UNSAFE-2026-0008.
    unsafe {
        let slots = core::ptr::addr_of!((*sched).contexts).cast::<C::TaskContext>();
        cpu.context_switch(&raw mut throwaway, slots.add(next_idx));
    }

    // `cpu.context_switch` does not return on this path — the caller frame is
    // abandoned. The loop satisfies `-> !` defensively.
    #[allow(
        clippy::empty_loop,
        reason = "unreachable: context_switch abandons this frame"
    )]
    loop {
        core::hint::spin_loop();
    }
}

// Unlike IrqGuard::with, this private bridge may suspend. Keep only
// a value on the pinned stack. Early returns from the closure also
// restore the invoking CPU's mask. No guard or lock spans a switch.
#[inline]
fn masked_handoff<C: Cpu, T>(cpu: &C, operation: impl FnOnce() -> T) -> T {
    let prior = cpu.disable_irqs();
    let outcome = operation();
    cpu.restore_irq_state(prior);
    outcome
}

/// Yield the current task cooperatively.
///
/// Re-enqueues the running task as `Ready` and switches to the head of the
/// ready queue. If the queue contains no other task, returns without a
/// switch.
///
/// # Errors
///
/// Returns [`SchedError::NoCurrentTask`] if called before [`start`].
///
/// # Panics
///
/// Panics if the ready queue is somehow full when re-enqueueing the current
/// task — a scheduler-invariant violation that cannot occur in correct code
/// (the running task is not in the queue, so at most `TASK_ARENA_CAPACITY-1`
/// other tasks are enqueued).
///
/// # Safety
///
/// See the "Shared safety contract" above this function's definition.
/// `sched` must satisfy *Pointer validity* and must not alias any live
/// `&mut Scheduler<C>` in the caller's scope.
pub unsafe fn yield_now<C: ContextSwitch + Cpu>(
    sched: *mut Scheduler<C>,
    cpu: &C,
    activate_address_space: impl FnOnce(DispatchTarget),
) -> Result<(), SchedError> {
    masked_handoff(cpu, || {
        debug_assert!(!sched.is_null(), "yield_now requires a scheduler");
        // Pre-switch work — momentary &mut Scheduler, dropped before the switch.
        let (current_idx, next_idx, target) = {
            // SAFETY: caller contract — `sched` is valid, exclusively-owned for
            // the duration of this inner block, and this `&mut` does not cross
            // the `cpu.context_switch` call below because the block ends first.
            // Rejected alternatives: see §Rejected safer alternatives in the
            // Shared safety contract above — `&mut self` on the bridge
            // reintroduces UNSAFE-2026-0012; a lock relocates the unsafety
            // and deadlocks under preemption. Audit: UNSAFE-2026-0014.
            let s = unsafe { &mut *sched };

            let current_handle = s.current.ok_or(SchedError::NoCurrentTask)?;
            let current_idx = s
                .live_index(current_handle)
                .ok_or(SchedError::NoCurrentTask)?;
            let current_is_idle = s.idle == Some(current_handle);

            // Mark current Ready (idempotent: idle and any regular running task
            // are already Ready by invariant; the assignment matches what
            // `add_task` and `register_idle` initialise to).
            s.task_states[current_idx] = TaskState::Ready;

            // Re-enqueue current ONLY if it is a regular task. Idle is never
            // in the ready queue per ADR-0026 — when idle is currently
            // running, it returns to the fallback slot via `s.idle`, not
            // through `ready.enqueue`. Cannot be full: the running task was
            // not in the ready queue (it was dequeued when it started running),
            // so at most TASK_ARENA_CAPACITY-1 other tasks are queued — the
            // exact invariant `enqueue_ready` encapsulates (shared with
            // `unblock_receiver_on`; see its doc for the panic rationale).
            if !current_is_idle {
                s.enqueue_ready(current_handle);
            }

            // Pick next: head of ready queue, or fall back to idle when empty.
            // Per ADR-0026, idle is the dispatcher's fallback — never a queue
            // resident. The fast-path early-return covers two cases:
            //   (a) current was a regular task and was just re-enqueued as the
            //       sole queue entry (single-task self-yield, no idle): dequeue
            //       returns current; no switch.
            //   (b) current is idle and queue is empty (idle yields to itself
            //       when no real task is ready): fallback resolves to current;
            //       no switch.
            let next_handle = match s.ready.dequeue() {
                Some(h) if h != current_handle => h,
                Some(_) => {
                    // Dequeue returned current itself (case a). No other ready
                    // task. Stay on current — nothing to switch to. Idle is
                    // not a useful fallback here because there is no event
                    // pending that idle's WFI could service.
                    return Ok(());
                }
                None => match s.idle {
                    Some(idle_h) if idle_h != current_handle => idle_h,
                    _ => {
                        // Either: queue empty and idle is None (no fallback
                        // exists; nothing to switch to); or idle is current
                        // (case b). Either way, no switch.
                        return Ok(());
                    }
                },
            };

            let next_idx = s.dispatch_index(next_handle);
            s.task_states[next_idx] = TaskState::Ready;
            s.current = Some(next_handle);

            // Validate even when the next task shares the kernel root.
            let target = s.target(next_idx);

            (current_idx, next_idx, target)
        }; // `s: &mut Scheduler<C>` drops here

        // Switch window — no `&mut Scheduler<C>` is live.
        debug_assert_ne!(
            current_idx, next_idx,
            "split-borrow invariant: current and next task indices must differ"
        );

        // Verify registration on every handoff. The BSP avoids a
        // redundant TTBR replacement when the empty root is live.
        activate_address_space(target);

        // SAFETY: `current_idx != next_idx` by construction (the running task is
        // never in the ready queue, so `next_handle != current_handle` → distinct
        // indices). Both indices are within [0, TASK_ARENA_CAPACITY). Interrupts
        // are disabled by `disable_irqs`. Rejected alternatives: context-switch is
        // register-save assembly with no safe-Rust equivalent (see
        // UNSAFE-2026-0008); the slot projection uses raw-pointer arithmetic
        // because `&mut Scheduler` spanning the switch would violate the
        // Shared safety contract's non-aliasing rule. Audit: UNSAFE-2026-0008.
        unsafe {
            let slots = core::ptr::addr_of_mut!((*sched).contexts).cast::<C::TaskContext>();
            cpu.context_switch(slots.add(current_idx), slots.add(next_idx));
        }

        Ok(())
    })
}

/// Send a message; if the send delivers to a waiting receiver, unblock that
/// receiver and yield the current task so the receiver can run.
///
/// # Errors
///
/// Returns [`SchedError::NoCurrentTask`] before sending if the current
/// registration is absent, stale or retired. Propagates [`IpcError`] as
/// [`SchedError::Ipc`].
///
/// # Safety
///
/// See the "Shared safety contract" above. Every `*mut` parameter must meet
/// *Pointer validity*. The four pointers must not alias each other or any
/// live `&mut` in the caller's scope.
#[allow(
    clippy::too_many_arguments,
    reason = "IPC bridge must forward all parameters that ipc_send requires"
)]
pub unsafe fn ipc_send_and_yield<C: ContextSwitch + Cpu>(
    sched: *mut Scheduler<C>,
    cpu: &C,
    ep_arena: *mut EndpointArena,
    queues: *mut IpcQueues,
    caller_table: *mut CapabilityTable,
    ep_cap: CapHandle,
    msg: Message,
    transfer: Option<CapHandle>,
    activate_address_space: impl FnOnce(DispatchTarget),
) -> Result<SendOutcome, SchedError> {
    masked_handoff(cpu, || {
        debug_assert!(!sched.is_null(), "ipc_send_and_yield requires a scheduler");
        debug_assert!(
            !ep_arena.is_null(),
            "ipc_send_and_yield requires an endpoint arena"
        );
        debug_assert!(!queues.is_null(), "ipc_send_and_yield requires IPC queues");
        debug_assert!(
            !caller_table.is_null(),
            "ipc_send_and_yield requires a caller table"
        );
        // Pre-switch work — momentary &muts, dropped before the switch.
        // SAFETY: caller contract — all four pointers are valid, distinct, and
        // exclusively-owned for the duration of this inner block. Distinctness is
        // load-bearing here: this block is the one site that holds *four* live
        // `&mut` referents at once (`s`/`arena_ref`/`queues_ref`/`table_ref`), so
        // soundness requires `sched`, `ep_arena`, `queues`, and `caller_table` to
        // point at four DISJOINT objects (the Shared safety contract's "must not
        // alias each other" clause) — otherwise two of these `&mut`s would alias.
        // Each `&mut` materialised in the tuple below lives only inside this block
        // and is dropped before the `yield_now` call site. Rejected alternatives: see
        // §Rejected safer alternatives in the Shared safety contract above —
        // `&mut` parameter receivers would pin the borrow across the switch
        // (reproducing UNSAFE-2026-0012); ADR-0021 §Decision outcome enumerates
        // the full alternative set. Audit: UNSAFE-2026-0014.
        let (outcome, needs_yield) = unsafe {
            let s: &mut Scheduler<C> = &mut *sched;
            let arena_ref: &mut EndpointArena = &mut *ep_arena;
            let queues_ref: &mut IpcQueues = &mut *queues;
            let table_ref: &mut CapabilityTable = &mut *caller_table;

            if !s.has_live_caller() {
                return Err(SchedError::NoCurrentTask);
            }

            // Resolve the endpoint handle up-front so it remains valid even after
            // `ipc_send` mutates the endpoint state.
            let ep_handle = Scheduler::<C>::resolve_ep_cap(table_ref, ep_cap)?;

            let outcome = ipc_send(arena_ref, queues_ref, ep_cap, table_ref, msg, transfer)?;

            let needs_yield = if outcome == SendOutcome::Delivered {
                s.unblock_receiver_on(ep_handle);
                true
            } else {
                false
            };

            (outcome, needs_yield)
        }; // All `&mut`s drop here.

        // Switch window — no `&mut` to any shared state is alive.
        if needs_yield {
            // SAFETY: `sched` still satisfies the caller contract; we have just
            // released our `&mut` so the re-entrant `yield_now` can acquire its
            // own momentary `&mut` without overlapping ours. Rejected
            // alternatives: passing the already-materialised `&mut Scheduler`
            // would violate the non-aliasing rule in the Shared safety contract
            // (the callee's switch spans this frame); see §Rejected safer
            // alternatives above. Audit: UNSAFE-2026-0014.
            unsafe {
                yield_now(sched, cpu, activate_address_space)?;
            }
        } else {
            // No yield happened, so the activation closure is unused. The
            // closure is `FnOnce` and consumed here by dropping; if the
            // BSP captured `&Mmu` + `&AddressSpaceArena<M>` there is no
            // side effect.
            drop(activate_address_space);
        }

        Ok(outcome)
    })
}

/// Receive a message; if none is ready, mark the current task `Blocked`,
/// switch to another ready task, and on resume collect the now-delivered
/// message.
///
/// # Errors
///
/// - [`SchedError::NoCurrentTask`] — absent, stale or retired caller before any receive.
/// - [`SchedError::Deadlock`] — the ready queue is empty after blocking
///   the current task (every task is waiting on IPC and no idle task is
///   registered). Both the **scheduler** state and the **endpoint** state
///   are restored before the return (see [`SchedError::Deadlock`]'s
///   *Rollback scope*): the Phase 1 `Idle → RecvWaiting` endpoint
///   transition is reversed via [`ipc_cancel_recv`] per [ADR-0032], so a
///   subsequent `ipc_recv_and_yield` on the same endpoint from the same
///   caller observes a clean `Idle` slot. Per [ADR-0022], registering an
///   idle task at boot makes this variant unreachable in the v1
///   cooperative workload.
/// - [`SchedError::Ipc`] — wraps [`IpcError`] failures from the underlying
///   [`ipc_recv`] calls. In particular,
///   [`IpcError::PendingAfterResume`] is returned when the resume-path
///   `ipc_recv` still returns `Pending` after a cooperative context switch
///   — a scheduler invariant violation. Per ADR-0022 *Revision notes*
///   second rider, the typed `Err` is the sole signal; no companion
///   `debug_assert!` fires (it was dropped as redundant with the typed
///   return and blocking the test that exercises this path).
///
/// # Safety
///
/// See the "Shared safety contract" above. Every `*mut` parameter must meet
/// *Pointer validity*. The four pointers must not alias each other or any
/// live `&mut` in the caller's scope.
///
/// [ADR-0022]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0022-idle-task-and-typed-scheduler-deadlock.md
/// [ADR-0032]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0032-endpoint-rollback-and-cancel-recv.md
#[allow(
    clippy::too_many_arguments,
    reason = "IPC bridge must forward all parameters that ipc_recv requires \
              plus the AS activation closure threaded into the Phase-2 \
              context-switch path"
)]
pub unsafe fn ipc_recv_and_yield<C: ContextSwitch + Cpu>(
    sched: *mut Scheduler<C>,
    cpu: &C,
    ep_arena: *mut EndpointArena,
    queues: *mut IpcQueues,
    caller_table: *mut CapabilityTable,
    ep_cap: CapHandle,
    activate_address_space: impl FnOnce(DispatchTarget),
) -> Result<RecvOutcome, SchedError> {
    masked_handoff(cpu, || {
        debug_assert!(!sched.is_null(), "ipc_recv_and_yield requires a scheduler");
        debug_assert!(
            !ep_arena.is_null(),
            "ipc_recv_and_yield requires an endpoint arena"
        );
        debug_assert!(!queues.is_null(), "ipc_recv_and_yield requires IPC queues");
        debug_assert!(
            !caller_table.is_null(),
            "ipc_recv_and_yield requires a caller table"
        );
        // Pre-Phase-1 guard: verify a current task exists *before* Phase 1
        // mutates endpoint state (Idle → RecvWaiting). If we deferred this
        // check to Phase 2 (as the original code did), a NoCurrentTask
        // early-return would leave the endpoint in RecvWaiting without a
        // matching ipc_cancel_recv rollback — neither the Deadlock path
        // nor any other recovery branch would clean it up.
        // SAFETY: read-only snapshot with no live exclusive borrow. A
        // receiver spanning this bridge would alias on resumption (ADR-0021).
        // Audit: UNSAFE-2026-0014.
        if !unsafe { (*sched).has_live_caller() } {
            return Err(SchedError::NoCurrentTask);
        }

        // Phase 1 — try non-blocking recv, momentary &muts.
        // SAFETY: caller contract — all pointers valid, distinct, and
        // exclusively-owned for this inner block. Each `&mut` materialised here
        // is dropped before the switch below. Rejected alternatives: see
        // §Rejected safer alternatives in the Shared safety contract above —
        // a `&mut`-parameter signature pins the borrow across the Phase 2
        // switch; Option B (scheduler owns the arenas) collapses the
        // kernel/cap / kernel/obj / kernel/ipc layering for no incremental
        // benefit. Audit: UNSAFE-2026-0014.
        let (ep_handle, outcome) = unsafe {
            let arena_ref: &mut EndpointArena = &mut *ep_arena;
            let queues_ref: &mut IpcQueues = &mut *queues;
            let table_ref: &mut CapabilityTable = &mut *caller_table;

            let ep_handle = Scheduler::<C>::resolve_ep_cap(table_ref, ep_cap)?;
            let outcome = ipc_recv(arena_ref, queues_ref, ep_cap, table_ref)?;
            (ep_handle, outcome)
        };

        if !matches!(outcome, RecvOutcome::Pending) {
            return Ok(outcome);
        }

        // Phase 2 — block current, dequeue next, switch. Momentary &mut to
        // scheduler only, dropped before the switch.
        //
        // Per ADR-0026, the dispatch chain is `ready.dequeue().or_else(|| idle)`
        // — idle is consulted only when the ready queue is empty. If both
        // halves are `None` (no other Ready task AND no idle registered),
        // every task in the system is blocked on IPC and the kernel cannot
        // make progress. Per [ADR-0032], that path restores the pre-call
        // shape of *both* the scheduler state (current + task_states slot)
        // and the endpoint state (the Phase 1 `Idle → RecvWaiting`
        // transition is reversed via `ipc_cancel_recv`) before returning
        // `Err(SchedError::Deadlock)`. The two rollbacks live in separate
        // momentary borrows: the scheduler `&mut` is dropped before the
        // endpoint borrows are taken, so no cross-arena alias is alive at
        // any instant. With idle registered (the v1 expected configuration),
        // Deadlock is structurally unreachable.
        //
        // [ADR-0032]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0032-endpoint-rollback-and-cancel-recv.md
        let dispatch = {
            // SAFETY: caller contract — `sched` valid and exclusive for this
            // block; `&mut` does not cross the switch below. Rejected
            // alternatives as above (Shared safety contract §Rejected safer
            // alternatives). Audit: UNSAFE-2026-0014.
            let s = unsafe { &mut *sched };
            // Pre-Phase-1 guard (above) guarantees current is Some here;
            // the ok_or is a defensive fallback for any future code path
            // that bypasses the guard.
            let current_handle = s.current.ok_or(SchedError::NoCurrentTask)?;
            let current_idx = s
                .live_index(current_handle)
                .ok_or(SchedError::NoCurrentTask)?;
            let prior_state = s.task_states[current_idx];
            debug_assert_eq!(
                prior_state,
                TaskState::Ready,
                "scheduler invariant: the running task's slot must be marked Ready"
            );
            s.task_states[current_idx] = TaskState::Blocked { on: ep_handle };
            s.current = None;

            // Mirror yield_now's guard: fall back to idle only when it is a
            // *distinct* task from current. If idle == current (e.g., the
            // idle task somehow called ipc_recv_and_yield), treating it as
            // a dispatch candidate would produce next_idx == current_idx —
            // the save and restore would target the same slot in violation
            // of the HAL contract, even though the arguments are raw.
            // The debug_assert at the switch site catches this in debug but
            // not in release, so we reject the self-dispatch here.
            if let Some(next_handle) = s
                .ready
                .dequeue()
                .or_else(|| s.idle.filter(|&idle_h| idle_h != current_handle))
            {
                let next_idx = s.dispatch_index(next_handle);
                s.task_states[next_idx] = TaskState::Ready;
                s.current = Some(next_handle);
                // Validate even when the next task shares the kernel root.
                let target = s.target(next_idx);
                Some((current_idx, next_idx, target))
            } else {
                // Restore so Err(Deadlock) leaves the scheduler unchanged.
                // The endpoint-side rollback runs after this block drops its
                // `&mut Scheduler<C>` (see the Deadlock branch below).
                s.task_states[current_idx] = prior_state;
                s.current = Some(current_handle);
                None
            }
        }; // `s: &mut Scheduler<C>` drops here.

        let Some((current_idx, next_idx, target)) = dispatch else {
            // Endpoint-side rollback per ADR-0032: reverse Phase 1's
            // `Idle → RecvWaiting` transition so the caller observes the
            // same endpoint state it had before the bridge was called.
            // Phase 1 just validated `ep_cap` with RECV; the cancel cannot
            // surface a new capability error (the ADR-0030 split variants
            // StaleHandle / WrongObjectKind / MissingRight) under v1's
            // single-thread cooperative invariant, so the result is asserted
            // in debug and discarded in release.
            // SAFETY: caller contract — `ep_arena`, `queues`, `caller_table`
            // valid + distinct for this momentary block; `ep_arena` and
            // `queues` are exclusively owned (`&mut` reborrows below),
            // `caller_table` is shared (`&` reborrow — recovery does not
            // mutate caller-table state, mirrored by UNSAFE-2026-0014's 4th
            // Amendment). The scheduler `&mut` was dropped at the end of
            // the dispatch block above; no cross-referent alias is alive
            // here. Audit: UNSAFE-2026-0014.
            let cancel_result = unsafe {
                let arena_ref: &mut EndpointArena = &mut *ep_arena;
                let queues_ref: &mut IpcQueues = &mut *queues;
                let table_ref: &CapabilityTable = &*caller_table;
                ipc_cancel_recv(arena_ref, queues_ref, ep_cap, table_ref)
            };
            debug_assert!(
                cancel_result.is_ok(),
                "ipc_cancel_recv on the same ep_cap that just passed Phase 1's validation \
             cannot fail under v1's cooperative single-thread invariant"
            );
            return Err(SchedError::Deadlock);
        };

        // Switch window — no `&mut` is alive.
        debug_assert_ne!(
            current_idx, next_idx,
            "split-borrow invariant: current and next task indices must differ"
        );
        {
            // Verify registration on every handoff. The BSP avoids a
            // redundant TTBR replacement when the empty root is live.
            activate_address_space(target);

            // SAFETY: `current_idx != next_idx` (running task was removed from
            // the ready queue before dequeue); both indices in range. Rejected
            // alternatives: context-switch is register-save assembly, no safe
            // Rust equivalent (UNSAFE-2026-0008); the slot projection uses
            // raw-pointer arithmetic to avoid any live context borrow per
            // the Shared safety contract. Audit: UNSAFE-2026-0008.
            unsafe {
                let slots = core::ptr::addr_of_mut!((*sched).contexts).cast::<C::TaskContext>();
                cpu.context_switch(slots.add(current_idx), slots.add(next_idx));
            }
        }

        // Phase 3 — resumed; collect the delivered message.
        // SAFETY: caller contract — arenas/queues/table still valid; the
        // `&mut`s reacquired here did not exist during the switch. Rejected
        // alternatives: reusing the Phase 1 `&mut`s would carry them across
        // the switch (UNSAFE-2026-0012 hazard); the re-acquisition discipline
        // here is the per-phase pattern that Shared safety contract §Rejected
        // safer alternatives argues for. Audit: UNSAFE-2026-0014.
        let result = unsafe {
            let arena_ref = &mut *ep_arena;
            let queues_ref = &mut *queues;
            let table_ref = &mut *caller_table;
            ipc_recv(arena_ref, queues_ref, ep_cap, table_ref)
        };

        // A second `Pending` result is a scheduler bug — the sender should
        // have delivered before unblocking this task. Per ADR-0022 the bridge
        // returns `Err(SchedError::Ipc(IpcError::PendingAfterResume))` in this
        // case; the typed return *is* the loud signal (unhandled, it surfaces
        // at the caller's error path and carries the bridge's context), so a
        // redundant `debug_assert!` that made the condition untestable is not
        // kept.
        match result {
            Ok(RecvOutcome::Pending) => Err(SchedError::Ipc(IpcError::PendingAfterResume)),
            Ok(outcome) => Ok(outcome),
            Err(e) => Err(SchedError::Ipc(e)),
        }
    })
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::expect_used,
    reason = "test pragmas not permitted in production kernel code"
)]
mod tests {
    use super::*;
    use crate::mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE;
    use crate::obj::arena::SlotId;
    use crate::obj::endpoint::EndpointHandle;
    use tyrne_test_hal::{FakeContextSwitch, FakeTaskContext};

    // ── FakeCpu ───────────────────────────────────────────────────────────────
    //
    // The scheduler's `C: ContextSwitch + Cpu` bound requires a single type
    // implementing both traits. `tyrne_test_hal` deliberately splits these into
    // `FakeCpu` (Cpu) and `FakeContextSwitch` (ContextSwitch) — matching the
    // production ADR-0020 split — so this module composes them into one type
    // and delegates each trait to the matching shared fake. This replaces the
    // former hand-rolled inline `FakeCpu`/`FakeCtx` doubles that had drifted
    // from the shared ones (master-review X4c-005 "no shared ContextSwitch
    // fake" + X4c-002 "IrqState polarity drift"): the IRQ-mask state is now the
    // shared, DAIF-polarity `tyrne_test_hal::FakeCpu` (`IrqState(0)` = enabled),
    // so scheduler tests can observe IRQ-mask transitions across a switch, and
    // the context-switch counter is the shared `FakeContextSwitch`. Both inner
    // fakes use `std::sync::Mutex` for their interior state, so `FakeCpu` is
    // `Send + Sync` automatically — no test-only `unsafe impl Send/Sync` is
    // needed (closing X3-004 for this type).

    /// Task context modelled by the shared fakes. Carries a `switched` flag
    /// (set by `FakeContextSwitch::context_switch`) plus the recorded
    /// init-context arguments; the scheduler stores one per slot in
    /// `Scheduler::contexts`.
    type FakeCtx = FakeTaskContext;

    /// Composite test `Cpu` + `ContextSwitch`, delegating to the shared
    /// `tyrne_test_hal` fakes (see the module-section comment above).
    #[derive(Default)]
    struct FakeCpu {
        cpu: tyrne_test_hal::FakeCpu,
        cs: FakeContextSwitch,
    }

    impl FakeCpu {
        fn new() -> Self {
            Self::default()
        }

        /// Whether IRQs are currently enabled on the underlying shared fake.
        /// Lets a test assert IRQ-mask transitions across a `context_switch`.
        fn irqs_enabled(&self) -> bool {
            self.cpu.irqs_enabled()
        }

        /// Number of `context_switch` calls recorded by the shared fake.
        fn switch_count(&self) -> u64 {
            self.cs.switch_count()
        }
    }

    impl Cpu for FakeCpu {
        fn current_core_id(&self) -> tyrne_hal::CoreId {
            self.cpu.current_core_id()
        }
        fn disable_irqs(&self) -> tyrne_hal::IrqState {
            self.cpu.disable_irqs()
        }
        fn restore_irq_state(&self, state: tyrne_hal::IrqState) {
            self.cpu.restore_irq_state(state);
        }
        fn wait_for_interrupt(&self) {
            self.cpu.wait_for_interrupt();
        }
        fn instruction_barrier(&self) {
            self.cpu.instruction_barrier();
        }
    }

    impl ContextSwitch for FakeCpu {
        type TaskContext = FakeCtx;

        /// # Safety
        ///
        /// Supply disjoint live HAL slots and exclusive access to the save slot.
        // SAFETY: The test scheduler owns both pinned slots and ends borrows
        // before transfer. The fake must exercise the raw HAL signature.
        unsafe fn context_switch(
            &self,
            current: *mut Self::TaskContext,
            next: *const Self::TaskContext,
        ) {
            assert!(!self.irqs_enabled(), "IRQ unmasked at the actual switch");
            // SAFETY: delegates to the shared `FakeContextSwitch`, which
            // performs no real register save/restore — it only records. The
            // trait contract is inherited; the fake never dereferences a real
            // context. (Test-only; exempt from audit-log entries per
            // unsafe-policy §3 / X3-003.)
            unsafe { self.cs.context_switch(current, next) };
        }

        unsafe fn init_context(
            &self,
            ctx: &mut Self::TaskContext,
            entry: fn() -> !,
            stack_top: *mut u8,
        ) {
            // SAFETY: delegates to the shared `FakeContextSwitch::init_context`,
            // which records the requested entry/stack and never dereferences
            // `stack_top` or calls `entry`. (Test-only; see above.)
            unsafe { self.cs.init_context(ctx, entry, stack_top) };
        }

        unsafe fn init_user_context(
            &self,
            ctx: &mut Self::TaskContext,
            user_entry: VirtAddr,
            user_sp: VirtAddr,
            kernel_stack_top: VirtAddr,
        ) {
            // SAFETY: delegates to the shared
            // `FakeContextSwitch::init_user_context`, which records the
            // requested user entry / user SP / kernel stack and never performs
            // a real EL0 entry or dereferences any of them. (Test-only; exempt
            // from audit-log entries per unsafe-policy §3 / X3-003.)
            unsafe {
                self.cs
                    .init_user_context(ctx, user_entry, user_sp, kernel_stack_top);
            }
        }
    }

    // ── Helpers ───────────────────────────────────────────────────────────────

    fn task_handle(index: u16) -> TaskHandle {
        TaskHandle::from_slot(SlotId::from_parts(index, 0))
    }

    fn fill_ready_queue(sched: &mut Scheduler<FakeCpu>) {
        // A full registration queue is simulated directly. Normal callers
        // register each live task exactly once.
        for index in 0..crate::obj::TASK_ARENA_CAPACITY {
            let handle = task_handle(u16::try_from(index).unwrap());
            sched.ready.enqueue(handle).unwrap();
        }
    }

    fn ep_handle(index: u16) -> EndpointHandle {
        EndpointHandle::from_slot(SlotId::from_parts(index, 0))
    }

    fn spin_entry() -> fn() -> ! {
        || loop {
            core::hint::spin_loop();
        }
    }

    /// Test-only stack with guaranteed 16-byte alignment, satisfying the
    /// contract of [`ContextSwitch::init_context`]. `FakeCpu::init_context`
    /// is a no-op, so the alignment is not strictly required by the tests,
    /// but it is stated here so the SAFETY comment is accurate and so the
    /// helper is reusable if a real `init_context` is ever wired into tests.
    #[repr(C, align(16))]
    struct AlignedStack<const N: usize>([u8; N]);

    impl<const N: usize> AlignedStack<N> {
        fn new() -> Self {
            Self([0u8; N])
        }
        fn top(&mut self) -> *mut u8 {
            self.0.as_mut_ptr_range().end
        }
    }

    // ── SchedQueue tests ──────────────────────────────────────────────────────

    #[test]
    fn queue_enqueue_dequeue_fifo_order() {
        let mut q: SchedQueue<4> = SchedQueue::new();
        let h0 = task_handle(0);
        let h1 = task_handle(1);
        q.enqueue(h0).unwrap();
        q.enqueue(h1).unwrap();
        assert_eq!(q.dequeue(), Some(h0));
        assert_eq!(q.dequeue(), Some(h1));
        assert_eq!(q.dequeue(), None);
    }

    #[test]
    fn queue_full_returns_error() {
        let mut q: SchedQueue<2> = SchedQueue::new();
        q.enqueue(task_handle(0)).unwrap();
        q.enqueue(task_handle(1)).unwrap();
        assert!(q.enqueue(task_handle(2)).is_err());
    }

    #[test]
    fn queue_empty_dequeue_is_none() {
        let mut q: SchedQueue<4> = SchedQueue::new();
        assert!(q.dequeue().is_none());
    }

    #[test]
    fn queue_wraps_around() {
        let mut q: SchedQueue<2> = SchedQueue::new();
        q.enqueue(task_handle(0)).unwrap();
        q.dequeue();
        q.enqueue(task_handle(1)).unwrap();
        assert_eq!(q.dequeue(), Some(task_handle(1)));
    }

    #[test]
    fn queue_len_and_is_empty() {
        let mut q: SchedQueue<4> = SchedQueue::new();
        assert!(q.is_empty());
        assert_eq!(q.len(), 0);
        q.enqueue(task_handle(0)).unwrap();
        assert!(!q.is_empty());
        assert_eq!(q.len(), 1);
    }

    // ── Scheduler state-transition tests ─────────────────────────────────────

    #[test]
    fn add_task_sets_ready_state_and_stores_handle() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let h = task_handle(0);
        let mut stack = AlignedStack::<512>::new();
        // SAFETY: stack is 512 bytes and 16-byte aligned (AlignedStack repr).
        // FakeCpu::init_context is a no-op so the stack is never actually used.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    stack.top(),
                )
                .unwrap();
        };
        assert_eq!(sched.task_states[0], TaskState::Ready);
        assert_eq!(sched.task_handles[0], Some(h));
        assert_eq!(sched.ready.len(), 1);
    }

    #[test]
    fn start_prelude_dispatches_next_ready_overwriting_current() {
        // The selection step `task_exit_current` (T-028) relies on: with a
        // `current` task set (the exiting task, already dequeued when it was
        // dispatched) and another task Ready, `start_prelude` dequeues the next
        // Ready task and **overwrites `current`** with it — the exiting task is
        // dropped (it is neither `current` nor in the ready queue afterwards,
        // and is never re-enqueued). This is the host-testable core of
        // `task_exit_current`; its `run_dispatched` tail (`-> !` + context
        // switch) is exercised by the QEMU smoke (like `start`).
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let a = task_handle(0);
        let b = task_handle(1);
        let mut sa = AlignedStack::<512>::new();
        let mut sb = AlignedStack::<512>::new();
        // SAFETY: 512-byte, 16-byte-aligned stacks; `FakeCpu::init_context` is a
        // no-op, so the stacks are never dereferenced.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    a,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    sa.top(),
                )
                .unwrap();
            sched
                .add_task(
                    &cpu,
                    b,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    sb.top(),
                )
                .unwrap();
        }
        // Simulate A being the running (exiting) task: dequeued from ready +
        // set `current`, exactly the state when A calls `task_exit`.
        assert_eq!(sched.ready.dequeue(), Some(a));
        sched.current = Some(a);
        assert_eq!(sched.ready.len(), 1, "B remains Ready");

        // `task_exit_current`'s selection step.
        // SAFETY: `sched` is a valid, exclusively-owned pointer; no aliased
        // `&mut Scheduler` is live across this call.
        let next_idx = unsafe { start_prelude(core::ptr::from_mut(&mut sched)) };

        assert_eq!(
            next_idx,
            b.slot().index() as usize,
            "dispatches the next Ready task (B)"
        );
        assert_eq!(
            sched.current,
            Some(b),
            "current overwritten to B — the exiting A is dropped"
        );
        assert_eq!(
            sched.ready.len(),
            0,
            "B dequeued; the exiting A was never re-enqueued"
        );
    }

    #[test]
    fn add_user_task_seeds_el0_context_and_enqueues_ready() {
        for user_entry in [0, 0x0080_0000] {
            check_el0_entry(user_entry);
        }
    }

    fn check_el0_entry(user_entry: usize) {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let h = task_handle(0);
        let mut kstack = AlignedStack::<512>::new();
        let ktop = kstack.top();
        // Opaque userspace VAs — the fake records but never dereferences them.
        let user_sp = user_entry.checked_add(0x2000).unwrap();
        // A capability-table the binding points at — never dereferenced here
        // (no syscall is dispatched in this test).
        let mut table = CapabilityTable::new();
        let table_ptr: *mut CapabilityTable = core::ptr::addr_of_mut!(table);

        // SAFETY: `ktop` is one-past a 512-byte, 16-byte-aligned kernel stack
        // (AlignedStack repr); `FakeCpu::init_user_context` only records, so
        // `user_entry` / `user_sp` / `ktop` are never dereferenced and no real
        // EL0 entry occurs; `table_ptr` is a valid pointer to a stack-local
        // table the scheduler only records (gate #3).
        unsafe {
            sched
                .add_user_task(
                    &cpu,
                    h,
                    AddressSpaceHandle::test_handle(1, 0),
                    user_entry,
                    user_sp,
                    ktop,
                    table_ptr,
                )
                .unwrap();
        };

        // Registered + enqueued exactly like add_task …
        assert_eq!(sched.task_states[0], TaskState::Ready);
        assert_eq!(sched.task_handles[0], Some(h));
        assert_eq!(
            sched.task_address_space_handles[0],
            Some(AddressSpaceHandle::test_handle(1, 0))
        );
        // … and the gate-#3 bindings are recorded: the cap-table pointer + the
        // [entry_va, stack_top_va) user-access window.
        assert_eq!(sched.task_cap_tables[0], Some(table_ptr));
        assert_eq!(
            sched.task_user_windows[0],
            Some(UserAccessWindow::new(VirtAddr(user_entry), 0x2000))
        );
        assert_eq!(sched.ready.len(), 1);
        // … but seeded via the EL0 first-entry path (not init_context): the
        // context carries the user entry / user SP and the kernel stack (its
        // SP_EL1), with is_user set. Pins the enter_el0 hand-off contract.
        assert!(sched.contexts[0].is_user);
        assert_eq!(sched.contexts[0].entry_addr, user_entry);
        assert_eq!(sched.contexts[0].user_sp, user_sp);
        assert_eq!(sched.contexts[0].stack_top, ktop as usize);
    }

    fn assert_invalid_stack_rejected(
        kernel_stack_top: *mut u8,
        user_sp: usize,
        expected: SchedError,
    ) {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let handle = task_handle(0);

        // SAFETY: the rejected stack geometry returns before context
        // initialization and before any capability binding is inspected.
        let result = unsafe {
            sched.add_user_task(
                &cpu,
                handle,
                AddressSpaceHandle::test_handle(1, 0),
                0x0080_0000,
                user_sp,
                kernel_stack_top,
                core::ptr::null_mut(),
            )
        };
        assert_eq!(result, Err(expected));
        assert!(!sched.contexts[0].is_user);
        assert_eq!(sched.task_states[0], TaskState::Idle);
        assert!(sched.task_handles[0].is_none());
        assert!(sched.task_address_space_handles[0].is_none());
        assert!(sched.task_cap_tables[0].is_none());
        assert!(sched.task_user_windows[0].is_none());
        assert_eq!(sched.ready.len(), 0);
    }

    #[test]
    fn add_user_task_rejects_null_kernel_stack() {
        assert_invalid_stack_rejected(
            core::ptr::null_mut(),
            0x0080_2000,
            SchedError::InvalidKernelStack,
        );
    }

    #[test]
    fn add_user_task_rejects_misaligned_kernel_stack() {
        let mut stack = AlignedStack::<512>::new();
        assert_invalid_stack_rejected(
            stack.top().wrapping_sub(1),
            0x0080_2000,
            SchedError::InvalidKernelStack,
        );
    }

    #[test]
    fn add_user_task_rejects_zero_user_stack() {
        let mut stack = AlignedStack::<512>::new();
        assert_invalid_stack_rejected(stack.top(), 0, SchedError::InvalidUserStack);
    }

    #[test]
    fn add_user_task_rejects_misaligned_user_stack() {
        let mut stack = AlignedStack::<512>::new();
        assert_invalid_stack_rejected(stack.top(), 0x0080_2001, SchedError::InvalidUserStack);
    }

    #[test]
    fn add_task_rejects_a_full_queue_without_initializing_the_context() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut stack = AlignedStack::<512>::new();
        fill_ready_queue(&mut sched);
        let context_before = sched.contexts[0].clone();
        // SAFETY: the stack is aligned, has 512 live bytes, and the fake
        // never runs the task. Exercising the real registration path is
        // necessary to observe a partial context write. Audit: UNSAFE-2026-0009.
        let result = unsafe {
            sched.add_task(
                &cpu,
                task_handle(0),
                BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                spin_entry(),
                stack.top(),
            )
        };
        assert_eq!(result, Err(SchedError::QueueFull));
        assert_eq!(sched.contexts[0], context_before);
        assert_eq!(sched.task_states[0], TaskState::Idle);
        assert!(sched.task_handles[0].is_none());
        assert!(sched.task_address_space_handles[0].is_none());
        assert_eq!(sched.ready.len(), crate::obj::TASK_ARENA_CAPACITY);
    }

    #[test]
    #[should_panic(expected = "ready queue full on infallible enqueue")]
    fn enqueue_ready_panics_if_the_queue_is_full() {
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        fill_ready_queue(&mut sched);
        sched.enqueue_ready(task_handle(0));
    }

    #[test]
    fn add_user_task_rejects_a_full_queue_without_initializing_the_context() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut stack = AlignedStack::<512>::new();
        let mut table = CapabilityTable::new();
        let handle = task_handle(0);
        fill_ready_queue(&mut sched);
        let context_before = sched.contexts[0].clone();

        // SAFETY: the kernel stack and table remain valid for this call,
        // and the fake only records the synthetic EL0 addresses. The direct
        // call covers registration and context initialization together.
        // Audit: UNSAFE-2026-0032.
        let result = unsafe {
            sched.add_user_task(
                &cpu,
                handle,
                BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                0x0080_0000,
                0x0080_2000,
                stack.top(),
                core::ptr::from_mut(&mut table),
            )
        };
        assert_eq!(result, Err(SchedError::QueueFull));
        assert_eq!(sched.contexts[0], context_before);
        assert_eq!(sched.task_states[0], TaskState::Idle);
        assert!(sched.task_handles[0].is_none());
        assert!(sched.task_address_space_handles[0].is_none());
        assert!(sched.task_cap_tables[0].is_none());
        assert!(sched.task_user_windows[0].is_none());
        assert_eq!(sched.ready.len(), crate::obj::TASK_ARENA_CAPACITY);
    }

    #[test]
    fn current_accessors_resolve_running_task_bindings_or_none() {
        // Gate #3 (T-026): `current_user_table` / `current_address_space_handle`
        // / `current_user_window` resolve `self.current` → slot → the parallel
        // arrays. `None` when no task is current (the fail-closed signal); the
        // recorded binding once a task is the running `current`.
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        // Fresh scheduler: no current task → all None.
        assert!(sched.current_user_table().is_none());
        assert!(sched.current_address_space_handle().is_none());
        assert!(sched.current_user_window().is_none());

        let h = task_handle(0);
        let mut kstack = AlignedStack::<512>::new();
        let mut table = CapabilityTable::new();
        let table_ptr: *mut CapabilityTable = core::ptr::addr_of_mut!(table);
        let user_entry = 0x0080_0000usize;
        let user_sp = 0x0080_2000usize;
        // SAFETY: opaque VAs; `FakeCpu::init_user_context` only records; `table`
        // is a stack-local the scheduler only stores a pointer to (never derefs
        // here — no syscall is dispatched).
        unsafe {
            sched
                .add_user_task(
                    &cpu,
                    h,
                    AddressSpaceHandle::test_handle(1, 0),
                    user_entry,
                    user_sp,
                    kstack.top(),
                    table_ptr,
                )
                .unwrap();
        }
        // Registered (Ready) but not yet the running task → still None.
        assert!(sched.current_user_table().is_none());

        // Make it the running task (`current` is private but reachable from this
        // child test module; the scheduler normally sets it in start/yield_now).
        sched.current = Some(h);
        assert_eq!(sched.current_user_table(), Some(table_ptr));
        assert_eq!(
            sched.current_address_space_handle(),
            Some(AddressSpaceHandle::test_handle(1, 0))
        );
        assert_eq!(
            sched.current_user_window(),
            Some(UserAccessWindow::new(
                VirtAddr(user_entry),
                user_sp - user_entry
            ))
        );
    }

    #[test]
    fn registration_is_unique_and_retirement_cannot_reanimate_a_slot() {
        use crate::obj::task::{create_task, destroy_task, Task, TaskArena};
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut tasks = TaskArena::default();
        let space = AddressSpaceHandle::test_handle(1, 0);
        let other = AddressSpaceHandle::test_handle(2, 0);
        let a = create_task(&mut tasks, Task::new(0, space)).unwrap();
        let b = create_task(&mut tasks, Task::new(1, other)).unwrap();
        let mut first = CapabilityTable::new();
        let mut second = CapabilityTable::new();
        let mut stack = AlignedStack::<512>::new();
        let mut other_stack = AlignedStack::<512>::new();
        assert!(sched.before_dispatch(false));
        // SAFETY: Fakes only record these aligned private stacks and
        // stable table identities. The first call registers a live task,
        // later calls deliberately test rejected preflight before any
        // context is written. Audit: UNSAFE-2026-0032.
        unsafe {
            sched
                .add_user_task(&cpu, a, space, 4096, 8192, stack.top(), &raw mut first)
                .unwrap();
            for (h, root, ptr) in [
                (a, other, &raw mut second),
                (b, other, &raw mut first),
                (b, space, &raw mut second),
                (b, other, &raw mut second),
            ] {
                assert_eq!(
                    sched.add_user_task(&cpu, h, root, 4096, 8192, other_stack.top(), ptr),
                    Err(SchedError::Occupied)
                );
            }
            assert_eq!(
                sched.add_user_task(
                    &cpu,
                    b,
                    other,
                    8192,
                    8192,
                    other_stack.top(),
                    &raw mut second
                ),
                Err(SchedError::InvalidBinding)
            );
        }
        assert_eq!(sched.ready.len(), 1);
        assert_eq!(sched.task_handles[1], None);
        sched.current = sched.ready.dequeue();
        assert_eq!(sched.execution(&tasks), Some((a, space)));
        sched.current = Some(TaskHandle::from_slot(SlotId::from_parts(0, 1)));
        assert!(sched.current_user_table().is_none());
        assert!(sched.current_user_window().is_none());
        assert!(sched.current_address_space_handle().is_none());
        assert!(sched.execution(&tasks).is_none());
        sched.current = Some(a);
        sched.task_address_space_handles[0] = Some(other);
        assert!(sched.execution(&tasks).is_none());
        sched.task_address_space_handles[0] = Some(space);
        sched.retire_current();
        assert!(sched.current.is_none());
        assert_eq!(sched.task_states[0], TaskState::Retired);
        assert!(sched.live_index(a).is_none());
        assert!(sched.task_cap_tables[0].is_some());
        // Synthetic stale arena after retirement. Production never frees it.
        destroy_task(&mut tasks, a).unwrap();
        let replacement = create_task(&mut tasks, Task::new(2, other)).unwrap();
        assert_ne!(a, replacement);
        assert_eq!(a.slot().index(), replacement.slot().index());
        // SAFETY: Both private stack and table remain valid here. The
        // fake never enters EL0. Even a new generation with independent
        // bindings must fail before seeding. Audit: UNSAFE-2026-0032.
        let result = unsafe {
            sched.add_user_task(
                &cpu,
                replacement,
                other,
                4096,
                8192,
                other_stack.top(),
                &raw mut second,
            )
        };
        assert_eq!(result, Err(SchedError::Occupied));
        assert_eq!(sched.task_states[0], TaskState::Retired);
        assert_eq!(sched.task_handles[0], Some(a));
        assert!(sched.ready.is_empty());
        sched.current = Some(a);
        assert!(sched.execution(&tasks).is_none());
    }

    #[test]
    fn yield_now_switches_context_and_updates_current() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let h0 = task_handle(0);
        let h1 = task_handle(1);
        let mut s0 = AlignedStack::<512>::new();
        let mut s1 = AlignedStack::<512>::new();
        // SAFETY: stacks are 512 bytes and 16-byte aligned (AlignedStack repr).
        // FakeCpu::init_context is a no-op so the stacks are never actually used.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h0,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s0.top(),
                )
                .unwrap();
            sched
                .add_task(
                    &cpu,
                    h1,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s1.top(),
                )
                .unwrap();
        }
        // Simulate h0 running: it was dequeued when it started running.
        sched.ready.dequeue(); // removes h0 (head of queue)
        sched.current = Some(h0);
        // h1 is still in the queue.
        assert_eq!(sched.ready.len(), 1);

        // SAFETY: `sched` is a stack-local `Scheduler<FakeCpu>`; no aliasing
        // with any other task because the test harness is single-threaded.
        // `FakeCpu::context_switch` is a marker-only no-op, so the switch
        // never actually runs — the aliasing invariant is trivially satisfied.
        unsafe {
            yield_now(core::ptr::from_mut(&mut sched), &cpu, |_| {}).unwrap();
        }

        assert_eq!(sched.current, Some(h1));
        assert_eq!(sched.task_states[0], TaskState::Ready);
        assert_eq!(sched.task_states[1], TaskState::Ready);
        // FakeCpu::context_switch marks the saved (h0) context as switched.
        assert!(sched.contexts[0].switched);
    }

    /// `yield_now` masks IRQs across the `context_switch` (via the saved mask
    /// it constructs in the switch window) and restores them on return. This
    /// is only observable now that the scheduler tests use the shared
    /// DAIF-polarity `tyrne_test_hal::FakeCpu` (master-review MR-017): the old
    /// inline `FakeCpu` made `disable_irqs`/`restore_irq_state` no-ops, so the
    /// bridge's critical-section discipline could not be asserted at the host
    /// level. The bridge's whole soundness rests on IRQs actually being masked
    /// across the switch (ADR-0021), so pinning the round-trip here closes the
    /// "no host fake verifies IRQ state across the switch" gap (X4c-002).
    #[test]
    fn yield_now_masks_irqs_across_switch_and_restores_on_return() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let h0 = task_handle(0);
        let h1 = task_handle(1);
        let mut s0 = AlignedStack::<512>::new();
        let mut s1 = AlignedStack::<512>::new();
        // SAFETY: 16-byte aligned 512-byte stacks; init_context only records.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h0,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s0.top(),
                )
                .unwrap();
            sched
                .add_task(
                    &cpu,
                    h1,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s1.top(),
                )
                .unwrap();
        }
        sched.ready.dequeue(); // h0 starts running
        sched.current = Some(h0);

        for (iteration, enabled) in [true, false].into_iter().enumerate() {
            if !enabled {
                let _ = cpu.disable_irqs();
            }
            assert_eq!(cpu.irqs_enabled(), enabled);
            let mut activated = false;
            // SAFETY: exclusive stack-local scheduler. The fake verifies
            // the switch mask and writes only the exclusive save slot.
            unsafe {
                yield_now(core::ptr::from_mut(&mut sched), &cpu, |_| {
                    assert!(!cpu.irqs_enabled(), "unmasked during activation");
                    activated = true;
                })
                .unwrap();
            }
            assert!(activated);
            assert_eq!(cpu.switch_count(), iteration as u64 + 1);
            assert_eq!(cpu.irqs_enabled(), enabled);
        }
    }

    #[test]
    fn yield_now_with_no_current_returns_error() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        for enabled in [true, false] {
            if !enabled {
                let _ = cpu.disable_irqs();
            }
            // SAFETY: Exclusive stack-local scheduler, no aliases or switch.
            let result = unsafe {
                yield_now(core::ptr::from_mut(&mut sched), &cpu, |_| {
                    panic!("activation on error")
                })
            };
            assert_eq!(result, Err(SchedError::NoCurrentTask));
            assert_eq!(cpu.irqs_enabled(), enabled);
            assert_eq!(cpu.switch_count(), 0);
        }
    }

    // ── Activation hook tests (T-018 commit 4) ────────────────────────────────

    #[test]
    fn yield_now_validates_when_tasks_share_address_space() {
        // Even an unchanged AS requires the live registration check.
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();

        let h0 = task_handle(0);
        let h1 = task_handle(1);
        let mut s0 = AlignedStack::<512>::new();
        let mut s1 = AlignedStack::<512>::new();
        // Both tasks on the same (bootstrap) AS.
        // SAFETY: stack-local sched; FakeCpu's init_context is a no-op so the
        // stack-top pointers are not actually dereferenced.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h0,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s0.top(),
                )
                .unwrap();
            sched
                .add_task(
                    &cpu,
                    h1,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s1.top(),
                )
                .unwrap();
        }
        sched.current = Some(h0);
        sched.ready.dequeue(); // remove h0 from ready (mirror start_prelude's
                               // dispatch)

        let mut activated = None;
        // SAFETY: stack-local sched; FakeCpu's context_switch is a no-op.
        unsafe {
            yield_now(core::ptr::from_mut(&mut sched), &cpu, |h| {
                activated = Some(h);
            })
            .unwrap();
        }

        assert_eq!(
            activated,
            Some(DispatchTarget {
                task: h1,
                space: BOOTSTRAP_ADDRESS_SPACE_HANDLE
            }),
            "same-AS handoff must validate the target"
        );
    }

    #[test]
    fn yield_now_activates_when_tasks_differ_in_address_space() {
        // Pin ADR-0028 §Simulation row 3's switch-AS path: when current
        // and next tasks have distinct `AddressSpaceHandle`s, the
        // activation closure fires with the next task's handle.
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();

        let h0 = task_handle(0);
        let h1 = task_handle(1);
        let mut s0 = AlignedStack::<512>::new();
        let mut s1 = AlignedStack::<512>::new();

        let as_a = BOOTSTRAP_ADDRESS_SPACE_HANDLE; // slot 0
        let as_b = AddressSpaceHandle::test_handle(1, 0); // distinct slot

        let mut table = CapabilityTable::new();
        // SAFETY: distinct stacks and table, with an exclusive synthetic
        // user binding. The fake records addresses without accessing them.
        unsafe {
            sched
                .add_task(&cpu, h0, as_a, spin_entry(), s0.top())
                .unwrap();
            assert_eq!(
                sched.add_task(&cpu, h1, as_b, spin_entry(), s1.top()),
                Err(SchedError::InvalidBinding)
            );
            sched
                .add_user_task(&cpu, h1, as_b, 0x1000, 0x2000, s1.top(), &raw mut table)
                .unwrap();
        }
        sched.current = Some(h0);
        sched.ready.dequeue(); // remove h0 from ready

        let mut activated = None;
        // SAFETY: stack-local sched; FakeCpu's context_switch is a no-op.
        unsafe {
            yield_now(core::ptr::from_mut(&mut sched), &cpu, |h| {
                activated = Some(h);
            })
            .unwrap();
        }

        assert_eq!(
            activated,
            Some(DispatchTarget {
                task: h1,
                space: as_b
            }),
            "tasks differ in AS — activation closure must fire with the next task's AS handle"
        );
    }

    #[test]
    #[should_panic(expected = "stale scheduler context")]
    fn same_root_does_not_admit_a_stale_queued_generation() {
        let mut sched = Scheduler::<FakeCpu>::new();
        sched.task_handles[0] = Some(task_handle(0));
        sched.task_states[0] = TaskState::Ready;
        sched.task_address_space_handles[0] = Some(BOOTSTRAP_ADDRESS_SPACE_HANDLE);
        let stale = TaskHandle::from_slot(SlotId::from_parts(0, 1));
        sched.dispatch_index(stale);
    }

    #[test]
    fn unblock_receiver_on_moves_task_to_ready() {
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let h0 = task_handle(0);
        let ep = ep_handle(0);
        sched.task_states[0] = TaskState::Blocked { on: ep };
        sched.task_handles[0] = Some(h0);

        sched.unblock_receiver_on(ep);

        assert_eq!(sched.task_states[0], TaskState::Ready);
        assert_eq!(sched.ready.len(), 1);
    }

    #[test]
    fn unblock_receiver_on_wrong_ep_is_noop() {
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let h0 = task_handle(0);
        let ep0 = ep_handle(0);
        let ep1 = ep_handle(1);
        sched.task_states[0] = TaskState::Blocked { on: ep0 };
        sched.task_handles[0] = Some(h0);

        sched.unblock_receiver_on(ep1);

        assert_eq!(sched.task_states[0], TaskState::Blocked { on: ep0 });
        assert!(sched.ready.is_empty());
    }

    #[test]
    fn task_state_variants_are_distinct() {
        let ep = ep_handle(0);
        assert_ne!(TaskState::Idle, TaskState::Ready);
        assert_ne!(TaskState::Ready, TaskState::Blocked { on: ep });
        assert_ne!(TaskState::Idle, TaskState::Blocked { on: ep });
        assert_eq!(TaskState::Blocked { on: ep }, TaskState::Blocked { on: ep });
    }

    #[test]
    fn endpoint_resolution_preserves_scheduler_error_order() {
        let mut table = CapabilityTable::new();
        let wrong = table
            .insert_root(Capability::new(CapRights::empty(), CapObject::DebugConsole))
            .unwrap();
        let stale = CapHandle::from_raw(wrong.index(), wrong.generation() + 1);

        assert!(matches!(
            Scheduler::<FakeCpu>::resolve_ep_cap(&table, stale),
            Err(SchedError::Ipc(IpcError::StaleHandle))
        ));
        assert!(matches!(
            Scheduler::<FakeCpu>::resolve_ep_cap(&table, wrong),
            Err(SchedError::Ipc(IpcError::WrongObjectKind))
        ));
    }

    // ── ADR-0022 typed-error tests (T-007) ───────────────────────────────────

    use crate::cap::Capability;
    use crate::obj::endpoint::{create_endpoint, Endpoint};

    /// Helpers shared by the two ADR-0022 tests.
    fn setup_single_task_with_recv_cap(
        sched: &mut Scheduler<FakeCpu>,
        ep_arena: &mut EndpointArena,
        table: &mut CapabilityTable,
        task: TaskHandle,
        stack: &mut AlignedStack<512>,
    ) -> CapHandle {
        let cpu = FakeCpu::new();
        // SAFETY: 16-byte aligned, 512-byte stack; FakeCpu::init_context is
        // a no-op — stack is never actually used.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    task,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    stack.top(),
                )
                .unwrap();
        }
        // Simulate `start` having dispatched `task`: it was dequeued and is
        // now the running task.
        sched.ready.dequeue();
        sched.current = Some(task);

        let ep = create_endpoint(ep_arena, Endpoint::new(0)).unwrap();
        let cap = Capability::new(CapRights::RECV, CapObject::Endpoint(ep));
        table.insert_root(cap).unwrap()
    }

    #[test]
    fn invalid_caller_cannot_enqueue_consume_or_wait() {
        let cpu = FakeCpu::new();
        let mut sched = Scheduler::<FakeCpu>::new();
        let mut arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let ep = create_endpoint(&mut arena, Endpoint::new(0)).unwrap();
        let cap = table
            .insert_root(Capability::new(
                CapRights::SEND | CapRights::RECV,
                CapObject::Endpoint(ep),
            ))
            .unwrap();
        let msg = Message::default();
        let task = task_handle(0);
        sched.task_handles[0] = Some(task);
        sched.task_address_space_handles[0] = Some(BOOTSTRAP_ADDRESS_SPACE_HANDLE);
        for (caller, state) in [
            (
                TaskHandle::from_slot(SlotId::from_parts(0, 1)),
                TaskState::Ready,
            ),
            (task, TaskState::Retired),
        ] {
            sched.current = Some(caller);
            sched.task_states[0] = state;
            // SAFETY: disjoint stack locals outlive these calls. A rejected
            // caller cannot reach the fake context switch. Audit: UNSAFE-2026-0014.
            unsafe {
                assert!(matches!(
                    ipc_send_and_yield(
                        &raw mut sched,
                        &cpu,
                        &raw mut arena,
                        &raw mut queues,
                        &raw mut table,
                        cap,
                        msg,
                        None,
                        |_| unreachable!()
                    ),
                    Err(SchedError::NoCurrentTask)
                ));
                for queued in [false, true] {
                    if queued {
                        assert_eq!(
                            ipc_send(&mut arena, &mut queues, cap, &mut table, msg, None),
                            Ok(SendOutcome::Enqueued)
                        );
                    }
                    assert!(matches!(
                        ipc_recv_and_yield(
                            &raw mut sched,
                            &cpu,
                            &raw mut arena,
                            &raw mut queues,
                            &raw mut table,
                            cap,
                            |_| unreachable!()
                        ),
                        Err(SchedError::NoCurrentTask)
                    ));
                }
            }
            assert_eq!(
                ipc_recv(&mut arena, &mut queues, cap, &mut table),
                Ok(RecvOutcome::Received { msg, cap: None })
            );
            assert!(sched.ready.is_empty());
        }
    }

    #[test]
    fn ipc_recv_and_yield_returns_deadlock_when_ready_queue_empty() {
        // T-007 / ADR-0022: without an idle task, blocking the sole ready
        // task on IPC must return Err(SchedError::Deadlock) — not panic —
        // and the scheduler state must be restored to its pre-call shape.
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let mut stack = AlignedStack::<512>::new();
        let task = task_handle(0);

        let ep_cap = setup_single_task_with_recv_cap(
            &mut sched,
            &mut ep_arena,
            &mut table,
            task,
            &mut stack,
        );

        // Snapshot pre-call state.
        let prior_current = sched.current;
        let prior_state = sched.task_states[0];
        assert_eq!(prior_current, Some(task));
        assert_eq!(prior_state, TaskState::Ready);

        // SAFETY: all four pointers refer to stack-local test state owned
        // exclusively by this thread; no aliasing. FakeCpu::context_switch
        // is a no-op marker; the deadlock path returns before reaching it.
        let result = unsafe {
            ipc_recv_and_yield(
                core::ptr::from_mut(&mut sched),
                &cpu,
                core::ptr::from_mut(&mut ep_arena),
                core::ptr::from_mut(&mut queues),
                core::ptr::from_mut(&mut table),
                ep_cap,
                |_| {},
            )
        };

        assert!(
            matches!(result, Err(SchedError::Deadlock)),
            "expected Err(Deadlock), got {result:?}"
        );
        // Scheduler state must be restored.
        assert_eq!(sched.current, prior_current);
        assert_eq!(sched.task_states[0], prior_state);
        assert!(sched.ready.is_empty());

        // ADR-0032: endpoint state must also be restored. A fresh ipc_recv
        // on the same cap should observe Idle (returns Pending) rather
        // than the pre-fix RecvWaiting (which would have returned
        // QueueFull). The behavioural assertion mirrors the IPC-side
        // `cancel_recv_clears_recv_waiting_back_to_idle` test.
        let recv_outcome =
            crate::ipc::ipc_recv(&mut ep_arena, &mut queues, ep_cap, &mut table).unwrap();
        assert!(
            matches!(recv_outcome, RecvOutcome::Pending),
            "endpoint should be Idle after Deadlock-rollback; got {recv_outcome:?}"
        );
    }

    /// ADR-0032 / T-015: explicit regression test for the symmetric
    /// endpoint-state rollback. Pairs the scheduler-rollback assertion
    /// (already covered by `ipc_recv_and_yield_returns_deadlock_when_
    /// ready_queue_empty`) with the endpoint-state assertion as a
    /// dedicated, well-named regression guard. Empirical form of
    /// ADR-0032's Simulation table row 3b.
    #[test]
    fn ipc_recv_and_yield_deadlock_rolls_back_endpoint_state() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let mut stack = AlignedStack::<512>::new();
        let task = task_handle(0);

        let ep_cap = setup_single_task_with_recv_cap(
            &mut sched,
            &mut ep_arena,
            &mut table,
            task,
            &mut stack,
        );

        // SAFETY: pointers refer to stack-local test state; no aliasing.
        // FakeCpu::context_switch is a no-op marker; the deadlock path
        // returns before reaching it.
        let result = unsafe {
            ipc_recv_and_yield(
                core::ptr::from_mut(&mut sched),
                &cpu,
                core::ptr::from_mut(&mut ep_arena),
                core::ptr::from_mut(&mut queues),
                core::ptr::from_mut(&mut table),
                ep_cap,
                |_| {},
            )
        };
        assert!(matches!(result, Err(SchedError::Deadlock)));

        // Pre-fix behaviour: a second ipc_recv would observe RecvWaiting
        // (set by Phase 1) and return QueueFull. Post-fix: the ADR-0032
        // cancel call inside the Deadlock branch resets the slot to
        // Idle, so a second ipc_recv returns Pending — a fresh
        // registration on a clean slot.
        let recv_outcome =
            crate::ipc::ipc_recv(&mut ep_arena, &mut queues, ep_cap, &mut table).unwrap();
        assert!(
            matches!(recv_outcome, RecvOutcome::Pending),
            "ADR-0032 rollback failed: endpoint observed {recv_outcome:?}, \
             want RecvOutcome::Pending (a clean Idle re-registration)"
        );
    }

    /// R-Fix-3 regression: `ipc_recv_and_yield` called with no current
    /// task must return `NoCurrentTask` **without** mutating endpoint
    /// state (no `Idle → RecvWaiting` Phase-1 transition committed).
    /// Pre-fix the early-return happened only at Phase 2, after Phase 1
    /// had already mutated the endpoint — leaving it in `RecvWaiting`
    /// with no rollback path.
    #[test]
    fn ipc_recv_and_yield_with_no_current_task_leaves_endpoint_idle() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();

        // Mint an endpoint + RECV cap, but do NOT add_task or set
        // sched.current. The scheduler has no running task.
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let ep_cap = table
            .insert_root(Capability::new(CapRights::RECV, CapObject::Endpoint(ep)))
            .unwrap();

        assert_eq!(sched.current, None);

        // SAFETY: pointers refer to stack-local test state; no aliasing.
        let result = unsafe {
            ipc_recv_and_yield(
                core::ptr::from_mut(&mut sched),
                &cpu,
                core::ptr::from_mut(&mut ep_arena),
                core::ptr::from_mut(&mut queues),
                core::ptr::from_mut(&mut table),
                ep_cap,
                |_| {},
            )
        };

        assert!(
            matches!(result, Err(SchedError::NoCurrentTask)),
            "expected Err(NoCurrentTask), got {result:?}"
        );

        // Load-bearing assertion: endpoint must still be Idle (a fresh
        // ipc_recv returns Pending — RecvWaiting would have produced
        // QueueFull, the pre-fix-3 leak signature).
        let recv_outcome =
            crate::ipc::ipc_recv(&mut ep_arena, &mut queues, ep_cap, &mut table).unwrap();
        assert!(
            matches!(recv_outcome, RecvOutcome::Pending),
            "endpoint must be Idle on NoCurrentTask return; got {recv_outcome:?}"
        );
    }

    /// R-Fix-4 regression: when the registered idle task is itself the
    /// current task (e.g. idle erroneously calls a blocking primitive),
    /// the dispatcher must not pick idle as the next task — doing so
    /// would self-context-switch and break the distinct-slot contract
    /// even in release builds without the debug assertion.
    /// The fix at the `or_else(|| s.idle.filter(...))` guard rejects
    /// the self-dispatch and falls back to the Deadlock rollback.
    #[test]
    fn ipc_recv_and_yield_with_idle_as_current_returns_deadlock() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let mut s_idle = AlignedStack::<512>::new();
        let h_idle = task_handle(0);

        // Register idle, then promote idle to current (simulates idle
        // having been dispatched and then somehow invoking the IPC
        // blocking bridge — the latent path the guard closes).
        // SAFETY: stack-local scheduler; FakeCpu::init_context is a no-op.
        unsafe {
            register_idle(
                core::ptr::from_mut(&mut sched),
                &cpu,
                h_idle,
                BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                spin_entry(),
                s_idle.top(),
            );
        }
        sched.current = Some(h_idle);

        // Endpoint + RECV cap so Phase 1 commits cleanly.
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let ep_cap = table
            .insert_root(Capability::new(CapRights::RECV, CapObject::Endpoint(ep)))
            .unwrap();

        let prior_current = sched.current;
        let prior_state = sched.task_states[0];
        assert!(sched.ready.is_empty(), "ready queue must be empty");
        assert_eq!(sched.idle, Some(h_idle));
        assert_eq!(prior_current, Some(h_idle));

        // SAFETY: pointers refer to stack-local test state; no aliasing.
        // The self-dispatch guard rejects before context_switch.
        let result = unsafe {
            ipc_recv_and_yield(
                core::ptr::from_mut(&mut sched),
                &cpu,
                core::ptr::from_mut(&mut ep_arena),
                core::ptr::from_mut(&mut queues),
                core::ptr::from_mut(&mut table),
                ep_cap,
                |_| {},
            )
        };

        assert!(
            matches!(result, Err(SchedError::Deadlock)),
            "idle-is-current must surface as Deadlock, got {result:?}"
        );

        // Scheduler state restored.
        assert_eq!(sched.current, prior_current);
        assert_eq!(sched.task_states[0], prior_state);
        assert!(sched.ready.is_empty());

        // Endpoint state restored (ADR-0032 symmetric rollback).
        let recv_outcome =
            crate::ipc::ipc_recv(&mut ep_arena, &mut queues, ep_cap, &mut table).unwrap();
        assert!(
            matches!(recv_outcome, RecvOutcome::Pending),
            "ADR-0032 rollback failed on idle-self deadlock: got {recv_outcome:?}"
        );
    }

    /// `Cpu` + `ContextSwitch` test double that resets the `IpcQueues` state
    /// to `Idle` during `context_switch`, simulating the pathological
    /// "resumed without a delivery" scenario that
    /// `SchedError::Ipc(IpcError::PendingAfterResume)` is designed to catch.
    ///
    /// Like [`FakeCpu`], the [`Cpu`] surface delegates to the shared
    /// `tyrne_test_hal::FakeCpu` (DAIF-polarity IRQ state); only the
    /// `context_switch` body is bespoke (it must zero the queues, which the
    /// shared `FakeContextSwitch` cannot do).
    struct ResetQueuesCpu {
        cpu: tyrne_test_hal::FakeCpu,
        queues: *mut IpcQueues,
    }
    // SAFETY: test-only; the raw `*mut IpcQueues` refers to a stack-local
    // `IpcQueues` the single test thread exclusively owns, so transferring
    // `ResetQueuesCpu` is safe. The raw pointer is the only non-`Send`/`Sync`
    // field — `tyrne_test_hal::FakeCpu` is already `Send + Sync` via its
    // `Mutex`. (Test-only `unsafe impl`: per the unsafe-policy §3 test-only
    // exemption it needs a `// SAFETY:` but no `Audit:` tag — X3-003 / X3-004.)
    unsafe impl Send for ResetQueuesCpu {}
    // SAFETY: same reasoning as the Send impl above.
    unsafe impl Sync for ResetQueuesCpu {}

    impl ResetQueuesCpu {
        fn new(queues: *mut IpcQueues) -> Self {
            Self {
                cpu: tyrne_test_hal::FakeCpu::new(),
                queues,
            }
        }
    }

    impl Cpu for ResetQueuesCpu {
        fn current_core_id(&self) -> tyrne_hal::CoreId {
            self.cpu.current_core_id()
        }
        fn disable_irqs(&self) -> tyrne_hal::IrqState {
            self.cpu.disable_irqs()
        }
        fn restore_irq_state(&self, state: tyrne_hal::IrqState) {
            self.cpu.restore_irq_state(state);
        }
        fn wait_for_interrupt(&self) {
            self.cpu.wait_for_interrupt();
        }
        fn instruction_barrier(&self) {
            self.cpu.instruction_barrier();
        }
    }

    impl ContextSwitch for ResetQueuesCpu {
        type TaskContext = FakeCtx;
        /// # Safety
        ///
        /// Supply disjoint live HAL slots and exclusive access to the save slot.
        // SAFETY: The test scheduler owns both pinned slots and ends borrows
        // before transfer. The fake must exercise the raw HAL signature.
        unsafe fn context_switch(
            &self,
            current: *mut Self::TaskContext,
            _next: *const Self::TaskContext,
        ) {
            // SAFETY: The trait caller supplies an exclusive live save
            // slot. Simulate the save through the exact raw HAL boundary.
            unsafe { (*current).switched = true };
            // Reset all endpoint states to Idle so the resume-path
            // ipc_recv observes Pending (RecvWaiting would yield QueueFull
            // instead, which is covered by the existing IPC tests).
            // SAFETY: `queues` is valid per the test's construction and
            // not concurrently accessed. (Test-only; exempt from audit-log
            // entries per unsafe-policy §3 / X3-003.)
            unsafe {
                let q = &mut *self.queues;
                *q = IpcQueues::new();
            }
        }

        unsafe fn init_context(
            &self,
            _ctx: &mut Self::TaskContext,
            _entry: fn() -> !,
            _stack_top: *mut u8,
        ) {
        }

        unsafe fn init_user_context(
            &self,
            _ctx: &mut Self::TaskContext,
            _user_entry: VirtAddr,
            _user_sp: VirtAddr,
            _kernel_stack_top: VirtAddr,
        ) {
        }
    }

    #[test]
    fn ipc_recv_and_yield_resume_pending_returns_typed_err() {
        // T-007 / ADR-0022: if the resume-path ipc_recv observes Pending
        // after the cooperative switch, the bridge must return
        // Err(SchedError::Ipc(IpcError::PendingAfterResume)) instead of
        // letting Ok(Pending) propagate — where the caller's
        // `let RecvOutcome::Received { … } else panic!` would turn it into
        // a downstream panic. `ResetQueuesCpu` forces the pathological
        // state by zeroing the queues during context_switch.
        let mut sched: Scheduler<ResetQueuesCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let mut stack0 = AlignedStack::<512>::new();
        let mut stack1 = AlignedStack::<512>::new();
        let h0 = task_handle(0);
        let h1 = task_handle(1);

        // Set up the endpoint + cap before taking any raw pointers — the
        // `&mut ep_arena` and `&mut table` borrows below complete and
        // drop before we start building the raw-pointer configuration.
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        // Guard: test correctness depends on the resume-path ipc_recv
        // seeing state == Idle (so it returns Pending). ResetQueuesCpu
        // rewrites to IpcQueues::new() whose slot_generations are 0; the
        // endpoint's generation must match so reset_if_stale_generation
        // does not bump the state.
        assert_eq!(ep.slot().generation(), 0);
        let cap = Capability::new(CapRights::RECV, CapObject::Endpoint(ep));
        let ep_cap = table.insert_root(cap).unwrap();

        // Derive each raw pointer exactly once and reuse. Deriving a
        // fresh `&mut X` twice on the same referent invalidates the
        // earlier pointer's Stacked-Borrows tag per Rust's aliasing
        // model (miri catches this). This is the same discipline
        // ADR-0021 enforces on the production side — the test has to
        // honour it too, because `ResetQueuesCpu` caches a pointer to
        // `queues` that the bridge would otherwise re-borrow.
        let sched_ptr = core::ptr::from_mut(&mut sched);
        let ep_arena_ptr = core::ptr::from_mut(&mut ep_arena);
        let queues_ptr = core::ptr::from_mut(&mut queues);
        let table_ptr = core::ptr::from_mut(&mut table);

        let cpu = ResetQueuesCpu::new(queues_ptr);
        // SAFETY: 16-byte aligned 512-byte stacks; init_context is a no-op.
        // add_task uses `&mut self` on Scheduler, which temporarily
        // reborrows through `sched_ptr` — fine because the reborrow
        // ends before the bridge call below.
        unsafe {
            let s = &mut *sched_ptr;
            s.add_task(
                &cpu,
                h0,
                BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                spin_entry(),
                stack0.top(),
            )
            .unwrap();
            s.add_task(
                &cpu,
                h1,
                BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                spin_entry(),
                stack1.top(),
            )
            .unwrap();
            s.ready.dequeue();
            s.current = Some(h0);
        }

        // SAFETY: all four pointers refer to stack-local test state owned
        // exclusively by this thread; each was derived exactly once
        // above, so no tag-invalidating re-borrow happens here.
        let result = unsafe {
            ipc_recv_and_yield(
                sched_ptr,
                &cpu,
                ep_arena_ptr,
                queues_ptr,
                table_ptr,
                ep_cap,
                |_| {},
            )
        };

        assert!(
            matches!(result, Err(SchedError::Ipc(IpcError::PendingAfterResume))),
            "expected Err(Ipc(PendingAfterResume)), got {result:?}"
        );
    }

    // ── start_prelude (T-011) ─────────────────────────────────────────────────
    //
    // `start_prelude` is the dequeue + state-mutation half of `start`,
    // extracted in T-011 so a host test can assert on the post-call
    // scheduler state without invoking the assembly context-switch the
    // host harness cannot run. The two tests below cover the happy path
    // (one or more tasks queued) and the failure mode (no tasks queued —
    // a kernel programming error per ADR-0019). Refs: ADR-0019, T-011.

    #[test]
    fn start_prelude_dispatches_head_and_marks_ready() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let h0 = task_handle(0);
        let h1 = task_handle(1);
        let mut s0 = AlignedStack::<512>::new();
        let mut s1 = AlignedStack::<512>::new();
        // SAFETY: 16-byte aligned 512-byte stacks; FakeCpu init_context is
        // a no-op so the stack memory is never read by the test path.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h0,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s0.top(),
                )
                .unwrap();
            sched
                .add_task(
                    &cpu,
                    h1,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s1.top(),
                )
                .unwrap();
        }

        // Sanity: pre-call shape.
        assert_eq!(sched.ready.len(), 2);
        assert_eq!(sched.current, None);

        // SAFETY: stack-local single-threaded scheduler; no aliasing.
        let next_idx = unsafe { start_prelude(core::ptr::from_mut(&mut sched)) };

        assert_eq!(next_idx, 0, "FIFO head (h0) is dispatched first");
        assert_eq!(sched.task_states[next_idx], TaskState::Ready);
        assert_eq!(sched.current, Some(h0));
        assert_eq!(sched.ready.len(), 1, "h1 remains in the queue");
    }

    #[test]
    #[should_panic(expected = "empty ready queue")]
    fn start_prelude_panics_on_empty_ready_queue() {
        // No tasks added AND no idle registered — `start_prelude` must fire
        // the named panic (a kernel programming error: `start` cannot be
        // called before any task is registered, with or without idle).
        // ADR-0026 / T-014 tightened the panic message to mention idle, but
        // the substring "empty ready queue" remains for `should_panic`'s
        // expected-message matcher.
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        // SAFETY: stack-local scheduler; the panic is the assertion.
        let _ = unsafe { start_prelude(core::ptr::from_mut(&mut sched)) };
    }

    // ── ADR-0026 / T-014 idle-dispatch tests ─────────────────────────────────
    //
    // Three tests cover the structural fix that ADR-0026 introduced for the
    // 2026-05-06 B1 smoke regression. The first asserts `register_idle`'s
    // shape (handle in `Scheduler::idle`, not in `ready`); the second asserts
    // the dispatcher consults `idle` only when `ready` is empty; the third
    // reproduces the exact demo flow that hung the kernel under ADR-0022's
    // Option A and verifies the post-fix dispatcher routes correctly.
    // Refs: ADR-0026, T-014, [B1 smoke regression mini-retro].
    //
    // [B1 smoke regression mini-retro]: https://github.com/HodeTech/Tyrne/blob/main/docs/analysis/reviews/business-reviews/2026-05-06-B1-smoke-regression.md

    #[test]
    #[should_panic(expected = "register_idle called twice")]
    fn register_idle_rejects_a_second_registration() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut first_stack = AlignedStack::<512>::new();
        let mut second_stack = AlignedStack::<512>::new();
        for (index, stack) in [(0, first_stack.top()), (1, second_stack.top())] {
            // SAFETY: the scheduler is exclusively owned and the aligned
            // stacks remain live without any dispatch. The actual bridge
            // entry point enforces single registration. Audit: UNSAFE-2026-0014.
            unsafe {
                register_idle(
                    core::ptr::from_mut(&mut sched),
                    &cpu,
                    task_handle(index),
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    stack,
                );
            }
        }
    }

    #[test]
    fn register_idle_stores_handle_in_idle_slot_and_not_in_ready_queue() {
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let h_idle = task_handle(7);
        let mut s_idle = AlignedStack::<512>::new();

        // Pre-call shape: empty queue, idle slot None.
        assert!(sched.ready.is_empty());
        assert_eq!(sched.idle, None);

        // SAFETY: stack-local scheduler; FakeCpu::init_context is a no-op so
        // the stack memory is never actually read.
        unsafe {
            register_idle(
                core::ptr::from_mut(&mut sched),
                &cpu,
                h_idle,
                BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                spin_entry(),
                s_idle.top(),
            );
        }

        // Post-call shape: idle slot set, ready queue still empty (idle is
        // *never* enqueued).
        assert_eq!(sched.idle, Some(h_idle));
        assert!(
            sched.ready.is_empty(),
            "idle must not be enqueued — it lives in the fallback slot per ADR-0026"
        );
        // Idle's TaskState slot is Ready (available for dispatch); its
        // task_handles slot is set (so unblock_receiver_on's scan can find
        // the handle if it ever needs to — though idle is never Blocked).
        assert_eq!(sched.task_states[7], TaskState::Ready);
        assert_eq!(sched.task_handles[7], Some(h_idle));
    }

    #[test]
    fn dispatcher_picks_idle_only_when_ready_queue_empty() {
        // Setup: one regular task A (slot 0) registered + idle (slot 1)
        // registered. start_prelude must select A first; after A blocks,
        // the dispatcher (via ipc_recv_and_yield's fallback chain) must
        // select idle.
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let mut s_a = AlignedStack::<512>::new();
        let mut s_idle = AlignedStack::<512>::new();
        let h_a = task_handle(0);
        let h_idle = task_handle(1);

        // SAFETY: stack-local scheduler + 16-byte-aligned stacks; FakeCpu's
        // init_context / context_switch are no-ops.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h_a,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s_a.top(),
                )
                .unwrap();
            register_idle(
                core::ptr::from_mut(&mut sched),
                &cpu,
                h_idle,
                BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                spin_entry(),
                s_idle.top(),
            );
        }

        // start_prelude must pick A (head of ready queue), not idle.
        // SAFETY: stack-local scheduler.
        let next_idx = unsafe { start_prelude(core::ptr::from_mut(&mut sched)) };
        assert_eq!(next_idx, 0, "start_prelude picked idle ahead of regular A");
        assert_eq!(sched.current, Some(h_a));

        // Now block A on a freshly-created endpoint and call
        // ipc_recv_and_yield — the dispatcher's `ready.or(idle)` chain must
        // fall back to idle (queue is empty since A is the sole regular
        // task and is now blocking).
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let cap = Capability::new(CapRights::RECV, CapObject::Endpoint(ep));
        let ep_cap = table.insert_root(cap).unwrap();

        // SAFETY: pointer-derivation discipline as elsewhere; FakeCpu's
        // context_switch is a no-op marker. The path of interest is the
        // pre-switch dispatcher: select idle as fallback.
        let result = unsafe {
            ipc_recv_and_yield(
                core::ptr::from_mut(&mut sched),
                &cpu,
                core::ptr::from_mut(&mut ep_arena),
                core::ptr::from_mut(&mut queues),
                core::ptr::from_mut(&mut table),
                ep_cap,
                |_| {},
            )
        };

        // The bridge's Phase 3 re-runs ipc_recv after the (no-op) switch.
        // Because no sender has delivered, ipc_recv returns Pending again,
        // which the bridge maps to PendingAfterResume. We don't care about
        // the terminal Result here — the assertion of interest is that the
        // dispatcher *did* select idle as the next task during Phase 2.
        let _ = result;
        assert_eq!(
            sched.current,
            Some(h_idle),
            "dispatcher should fall back to idle when ready queue is empty"
        );
    }

    #[test]
    fn unblock_after_yield_dispatches_unblocked_receiver_not_idle() {
        // Reproduce the exact demo flow that hung under ADR-0022 Option A:
        //   1. B is Blocked on ep (waiting for IPC).
        //   2. A is current, queue is empty (B was the queue's only entry
        //      before it blocked; it was dequeued and removed when blocking).
        //   3. A calls ipc_send_and_yield: ipc_send delivers to B,
        //      unblock_receiver_on enqueues B → queue [B].
        //   4. yield_now re-enqueues A → queue [B, A] and dequeues head → B.
        //   5. The dispatcher MUST switch to B (not idle).
        //
        // Under ADR-0022 Option A, idle was at the FIFO head (added third by
        // kernel_entry's `add_task(B, A, idle)` ordering and rotated through
        // the ready queue), so step 5 selected idle and the kernel hung.
        // ADR-0026's fix removes idle from the FIFO entirely, so even with
        // idle registered, step 5 picks the just-unblocked B.
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let mut s_a = AlignedStack::<512>::new();
        let mut s_b = AlignedStack::<512>::new();
        let mut s_idle = AlignedStack::<512>::new();
        let h_a = task_handle(0);
        let h_b = task_handle(1);
        let h_idle = task_handle(2);

        // Endpoint with full SEND+RECV rights (simulating cap_a / cap_b
        // installed in distinct tables in the BSP would be more realistic;
        // a single shared table is fine for this dispatch-flow test).
        let ep = create_endpoint(&mut ep_arena, Endpoint::new(0)).unwrap();
        let cap = Capability::new(CapRights::SEND | CapRights::RECV, CapObject::Endpoint(ep));
        let ep_cap = table.insert_root(cap).unwrap();

        // Move endpoint into RecvWaiting via a real ipc_recv call — this
        // models B having already executed `ipc_recv_and_yield`'s Phase 1.
        let recv_outcome = ipc_recv(&mut ep_arena, &mut queues, ep_cap, &mut table).unwrap();
        assert!(matches!(recv_outcome, RecvOutcome::Pending));

        // SAFETY: stack-local scheduler + 16-byte-aligned stacks.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h_b,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s_b.top(),
                )
                .unwrap();
            sched
                .add_task(
                    &cpu,
                    h_a,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s_a.top(),
                )
                .unwrap();
            register_idle(
                core::ptr::from_mut(&mut sched),
                &cpu,
                h_idle,
                BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                spin_entry(),
                s_idle.top(),
            );
        }

        // Wire up the running shape: A is current; B is blocked on ep;
        // queue is empty (B was dequeued + blocked; A was dequeued).
        sched.ready.dequeue(); // h_b head → would have started running
        sched.ready.dequeue(); // h_a → about to be current
        sched.current = Some(h_a);
        sched.task_states[h_b.slot().index() as usize] = TaskState::Blocked { on: ep };
        assert!(
            sched.ready.is_empty(),
            "demo-flow precondition: queue is empty before A's send"
        );
        assert_eq!(
            sched.idle,
            Some(h_idle),
            "demo-flow precondition: idle is registered as fallback"
        );

        // A sends to B → ipc_send delivers (B was RecvWaiting); the bridge
        // unblocks B (queue becomes [B]); yield_now re-enqueues A (queue
        // becomes [B, A]); dispatcher dequeues B.
        // SAFETY: all four pointers refer to stack-local test state owned
        // exclusively by this single-threaded test. Each pointer is derived
        // exactly once from `core::ptr::from_mut`; no aliasing re-borrow.
        // FakeCpu's context_switch is a no-op marker; the path of interest
        // is the pre-switch dispatcher selecting B (not idle).
        let result = unsafe {
            ipc_send_and_yield(
                core::ptr::from_mut(&mut sched),
                &cpu,
                core::ptr::from_mut(&mut ep_arena),
                core::ptr::from_mut(&mut queues),
                core::ptr::from_mut(&mut table),
                ep_cap,
                send_msg(0xAAAA),
                None,
                |_| {},
            )
        };

        assert_eq!(result.unwrap(), SendOutcome::Delivered);
        assert_eq!(
            sched.current,
            Some(h_b),
            "REGRESSION GUARD: dispatcher selected idle instead of just-unblocked B \
             — this is the exact 2026-05-06 smoke-regression failure mode"
        );
        assert_ne!(
            sched.current,
            Some(h_idle),
            "idle must not be dispatched while a real Ready task exists (ADR-0026)"
        );
        assert_eq!(
            sched.task_states[h_a.slot().index() as usize],
            TaskState::Ready,
            "A re-enqueued as Ready by yield_now"
        );
        assert_eq!(
            sched.task_states[h_b.slot().index() as usize],
            TaskState::Ready,
            "B unblocked"
        );
        assert_eq!(
            sched.ready.len(),
            1,
            "queue holds A after the switch (idle is in the fallback slot, not the queue)"
        );
        // Idle's slot was never touched by the dispatch chain.
        assert_eq!(sched.idle, Some(h_idle));
    }

    // ── ipc_send_and_yield three-case bundle (T-011) ──────────────────────────
    //
    // T-007 covered the `Deadlock` and `PendingAfterResume` paths of
    // `ipc_recv_and_yield`. T-011 closes the symmetric gap on the send
    // side: the bridge has three terminal shapes — Delivered (deliver +
    // unblock + yield), Enqueued (no receiver yet, no yield), and Err
    // (ipc_send failed, scheduler state must not have moved). All three
    // are asserted below. Refs: ADR-0017, ADR-0019, ADR-0021.

    /// Build a `Capability` of given rights on a fresh endpoint, install
    /// it into `table`, and return both handles.
    fn setup_send_endpoint(
        ep_arena: &mut EndpointArena,
        table: &mut CapabilityTable,
        rights: CapRights,
    ) -> (EndpointHandle, CapHandle) {
        let ep = create_endpoint(ep_arena, Endpoint::new(0)).unwrap();
        let cap = Capability::new(rights, CapObject::Endpoint(ep));
        let cap_h = table.insert_root(cap).unwrap();
        (ep, cap_h)
    }

    fn send_msg(label: u64) -> Message {
        Message {
            label,
            params: [label, label, label],
        }
    }

    #[test]
    fn ipc_send_and_yield_delivered_unblocks_receiver_and_yields() {
        // Setup: h0 (sender, current), h1 (receiver, Blocked on ep).
        // The endpoint's IPC queue is in RecvWaiting because h1 already
        // ran ipc_recv before being context-switched out.
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let mut s0 = AlignedStack::<512>::new();
        let mut s1 = AlignedStack::<512>::new();
        let h0 = task_handle(0);
        let h1 = task_handle(1);

        let (ep, ep_cap) =
            setup_send_endpoint(&mut ep_arena, &mut table, CapRights::SEND | CapRights::RECV);

        // Move the endpoint into RecvWaiting via a real ipc_recv call.
        let recv_outcome = ipc_recv(&mut ep_arena, &mut queues, ep_cap, &mut table).unwrap();
        assert!(matches!(recv_outcome, RecvOutcome::Pending));

        // SAFETY: stacks are 16-byte aligned 512-byte buffers; FakeCpu
        // init_context is a no-op so the stack memory is never used.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h0,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s0.top(),
                )
                .unwrap();
            sched
                .add_task(
                    &cpu,
                    h1,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s1.top(),
                )
                .unwrap();
        }

        // Arrange the running shape: h0 is the current task; h1 is
        // blocked on `ep`. Both have already been popped from the ready
        // queue by their respective scheduler events.
        sched.ready.dequeue(); // h0 head → current
        sched.ready.dequeue(); // h1 → about to be marked Blocked
        sched.current = Some(h0);
        sched.task_states[1] = TaskState::Blocked { on: ep };

        let sched_ptr = core::ptr::from_mut(&mut sched);
        let arena_ptr = core::ptr::from_mut(&mut ep_arena);
        let queues_ptr = core::ptr::from_mut(&mut queues);
        let table_ptr = core::ptr::from_mut(&mut table);

        // SAFETY: all four pointers refer to stack-local test state
        // owned exclusively by this single-threaded test. Each pointer
        // was derived exactly once above; no aliasing re-borrow.
        let result = unsafe {
            ipc_send_and_yield(
                sched_ptr,
                &cpu,
                arena_ptr,
                queues_ptr,
                table_ptr,
                ep_cap,
                send_msg(42),
                None,
                |_| {},
            )
        };

        assert_eq!(result.unwrap(), SendOutcome::Delivered);
        assert_eq!(sched.current, Some(h1), "yield switched to unblocked h1");
        assert_eq!(
            sched.task_states[0],
            TaskState::Ready,
            "h0 re-enqueued as Ready"
        );
        assert_eq!(sched.task_states[1], TaskState::Ready, "h1 unblocked");
        assert_eq!(
            sched.ready.len(),
            1,
            "ready queue holds h0 after the switch"
        );
        assert!(
            sched.contexts[0].switched,
            "FakeCpu records that h0's context was saved",
        );
    }

    #[test]
    fn ipc_send_and_yield_enqueued_does_not_yield() {
        // Setup: h0 alone, no receiver. ipc_send returns Enqueued; the
        // bridge must NOT yield (needs_yield = false), so the scheduler
        // is structurally unchanged after the call.
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let mut s0 = AlignedStack::<512>::new();
        let h0 = task_handle(0);

        let (_, ep_cap) =
            setup_send_endpoint(&mut ep_arena, &mut table, CapRights::SEND | CapRights::RECV);

        // SAFETY: see prior tests.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h0,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s0.top(),
                )
                .unwrap();
        }
        sched.ready.dequeue();
        sched.current = Some(h0);

        let sched_ptr = core::ptr::from_mut(&mut sched);
        let arena_ptr = core::ptr::from_mut(&mut ep_arena);
        let queues_ptr = core::ptr::from_mut(&mut queues);
        let table_ptr = core::ptr::from_mut(&mut table);

        // SAFETY: pointer-derivation discipline as above.
        let result = unsafe {
            ipc_send_and_yield(
                sched_ptr,
                &cpu,
                arena_ptr,
                queues_ptr,
                table_ptr,
                ep_cap,
                send_msg(99),
                None,
                |_| {},
            )
        };

        assert_eq!(result.unwrap(), SendOutcome::Enqueued);
        assert_eq!(sched.current, Some(h0), "no switch on Enqueued");
        assert_eq!(sched.task_states[0], TaskState::Ready);
        assert_eq!(sched.ready.len(), 0, "ready queue still empty");
        assert!(
            !sched.contexts[0].switched,
            "FakeCpu did not record a save (no switch happened)",
        );
    }

    #[test]
    fn ipc_send_and_yield_send_error_preserves_scheduler_state() {
        // Setup: h0 (current), h1 (Ready in queue). The endpoint cap
        // grants RECV but not SEND, so `ipc_send` fails its rights check
        // with `IpcError::MissingRight` (ADR-0030: correct kind, missing
        // right). The bridge must surface this typed error and leave the
        // scheduler exactly as it was.
        // Symmetric to T-007's `ipc_recv_and_yield_returns_deadlock_…`
        // state-restore guarantee.
        let cpu = FakeCpu::new();
        let mut sched: Scheduler<FakeCpu> = Scheduler::new();
        let mut ep_arena = EndpointArena::default();
        let mut queues = IpcQueues::new();
        let mut table = CapabilityTable::new();
        let mut s0 = AlignedStack::<512>::new();
        let mut s1 = AlignedStack::<512>::new();
        let h0 = task_handle(0);
        let h1 = task_handle(1);

        // RECV-only cap → ipc_send's SEND check fails.
        let (_, ep_cap) = setup_send_endpoint(&mut ep_arena, &mut table, CapRights::RECV);

        // SAFETY: see prior tests.
        unsafe {
            sched
                .add_task(
                    &cpu,
                    h0,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s0.top(),
                )
                .unwrap();
            sched
                .add_task(
                    &cpu,
                    h1,
                    BOOTSTRAP_ADDRESS_SPACE_HANDLE,
                    spin_entry(),
                    s1.top(),
                )
                .unwrap();
        }
        sched.ready.dequeue(); // h0 → current
        sched.current = Some(h0);
        // h1 stays in the ready queue.

        // Snapshot pre-call scheduler shape.
        let prior_current = sched.current;
        let prior_state_0 = sched.task_states[0];
        let prior_state_1 = sched.task_states[1];
        let prior_ready_len = sched.ready.len();

        let sched_ptr = core::ptr::from_mut(&mut sched);
        let arena_ptr = core::ptr::from_mut(&mut ep_arena);
        let queues_ptr = core::ptr::from_mut(&mut queues);
        let table_ptr = core::ptr::from_mut(&mut table);

        // SAFETY: pointer-derivation discipline as above.
        let result = unsafe {
            ipc_send_and_yield(
                sched_ptr,
                &cpu,
                arena_ptr,
                queues_ptr,
                table_ptr,
                ep_cap,
                send_msg(0),
                None,
                |_| {},
            )
        };

        assert!(
            matches!(result, Err(SchedError::Ipc(IpcError::MissingRight))),
            "expected Err(Ipc(MissingRight)), got {result:?}"
        );
        // Scheduler state must be untouched.
        assert_eq!(sched.current, prior_current);
        assert_eq!(sched.task_states[0], prior_state_0);
        assert_eq!(sched.task_states[1], prior_state_1);
        assert_eq!(sched.ready.len(), prior_ready_len);
        assert!(
            !sched.contexts[0].switched,
            "no switch — error path returned before yield",
        );
    }
}
