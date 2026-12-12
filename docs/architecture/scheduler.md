# Scheduler design

Each initialized CPU owns a [pinned bank](../decisions/0051-pinned-core-state.md). CPU 0 alone dispatches the cooperative FIFO. It owns per-slot saved contexts and registration bindings, dispatches EL1 demo tasks and a real EL0 task, and switches through a raw-pointer bridge whose temporary mutable references end before the architectural switch. This chapter describes that current composition, including idle fallback, address-space activation and non-reclaiming task exit.

> **Last verified against:** 2026-12-12; source 35bd4e610b34194a928a155ecab2bee84c5cc20f; owner [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md).

## Context

[ADR-0019](../decisions/0019-scheduler-shape.md) fixes bounded FIFO scheduling; [ADR-0020](../decisions/0020-cpu-trait-v2-context-switch.md) defines the HAL context primitive; [ADR-0021](../decisions/0021-raw-pointer-scheduler-ipc-bridge.md) explains the borrow discipline. [ADR-0022](../decisions/0022-idle-task-and-typed-scheduler-deadlock.md) retains typed deadlock handling, while [ADR-0026](../decisions/0026-idle-dispatch-fallback.md) replaces FIFO-resident idle with a separate fallback slot. [Capabilities](../glossary.md) identify kernel objects; scheduler registration is an additional trusted kernel operation, not an EL0 task-creation syscall.

## Design

### Data structure

[`Scheduler<C: ContextSwitch + Cpu>`](../../kernel/src/sched/mod.rs) holds a bounded ready FIFO and parallel arrays indexed by the 16 Task slots. A Task's object identity and its saved CPU context are separate: the Task arena stores the object; the scheduler stores `C::TaskContext`.

| Field | Meaning |
|-------|---------|
| `ready` | Up to TASK_ARENA_CAPACITY queued handles; current is normally absent. |
| `task_states`, `task_handles` | Registration state and cached handle per slot. |
| `task_address_space_handles` | Per-slot AS used by activation. |
| `task_cap_tables` | Registered raw table pointers for EL0 caller binding. |
| `task_user_windows` | Registered user-range bounds for copy validation. |
| `contexts` | Opaque BSP saved state per slot. |
| `current` | Running handle; None before start and in a receive-transition window. |
| `idle` | Dedicated fallback handle, outside the FIFO. |

The EL1 A/B/idle tasks retain the bootstrap identity and use the empty low root under [ADR-0051](../decisions/0051-pinned-core-state.md). EL0 hello has its own user root. The kernel remains in shared privileged TTBR1 under [ADR-0033](../decisions/0033-kernel-high-half-migration.md).

### Lifecycle of a task slot

Registration and receive blocking use the following states. Exit stops dispatching a task but does not implement a transition back to an empty slot.

```mermaid
stateDiagram-v2
    [*] --> Idle: unregistered scheduler slot
    Idle --> Ready: add_task / add_user_task
    Ready --> Retired: task exit
    Ready --> Ready: cooperative yield
    Ready --> Blocked: receive bridge, no message
    Blocked --> Ready: delivered message wakes receiver
```

`Idle` is the state sentinel for an unregistered slot. `Ready` includes queued and currently executing tasks. `add_task` checks queue capacity before initializing context, then enqueues and records registration arrays. `QueueFull` leaves context and registration unchanged. The callers of `add_task`, `add_user_task` and `register_idle` must supply a live handle with a slot free of other registrations. The handle's generation and exclusive slot must remain valid for the full scheduler registration, including while a task is blocked. The registration paths also reject occupied slots, duplicate EL0 table identities and shared user handles. Exit marks a slot `Retired` and preserves backing. Dispatch checks the full registered handle. The dedicated idle task also occupies a slot even though it stays outside the ready queue.

`add_user_task` additionally takes the AS handle and caller table pointer, initializes the EL0 context and window, and binds the kernel stack. The cooperative scheduler accepts one EL0 registration and keeps it reserved through retirement. The compatibility SVC entry checks the frame at the top of that reserved stack. Both profiles check stack geometry before registration. The caller must keep the table, stack and context backing valid throughout the registration. [EL0 entry](../analysis/tasks/phase-b/T-023-el0-entry-context.md), [task construction](../analysis/tasks/phase-b/T-024-task-create-from-image.md), [initial userspace](../analysis/tasks/phase-b/T-028-el0-userspace-wireup.md) and [image build](../decisions/0039-userland-build-pipeline.md)

[ADR-0051](../decisions/0051-pinned-core-state.md) requires a matching live Task generation, registered AS, arena root and actual translation regime. The boot and measurement paths reject different live AS handles naming the same physical root before user registration. Every handoff passes a copied Task/AS pair from the selected registration to the validation hook, including transfers between kernel contexts. A verified empty root needs no repeat write. A mismatch stops before dispatch or user return. The recorded table pointer is an opaque identity. The BSP verifies it against the owning slot and borrows that table for one call. A verified context missing its table or window receives empty authority and `NoCurrentTask` for control calls.

`unblock_receiver_on(ep)` scans the bounded state array and queues the first matching blocked receiver. Depth-one IPC supplies the single-waiter discipline.

### Idle task and structural non-emptiness

`register_idle` installs a fallback context and handle. Selection uses `ready.dequeue().or(s.idle)`; idle never takes a FIFO turn ahead of ready work and has no numeric priority. Its entry repeatedly executes WFI, then yields, without explicitly unmasking IRQs. First dispatch masks IRQs before abandoning its caller frame; raw switch assembly leaves DAIF alone. The cooperative bridge masks before scheduler mutation and activation. Only a returning invocation restores its own saved mask, including on early error. Boot keeps DAIF masked through the first dispatch. Mask state and actual delivery still need verification before claiming idle wake. IRQ infrastructure exists, but the default demo arms no deadline and ends in Task A's busy-spin; retained smoke does not exercise idle/WFI or timer wake.

Without a ready task or idle, `start` panics as a boot programming error. The receive bridge returns `SchedError::Deadlock` when blocking would leave no dispatch target; it rolls back current/state and cancels the just-registered endpoint receive. These defensive paths remain tested even though the normal BSP registers idle. Registration and queue invariants, rather than a universal panic-free claim, explain normal dispatch.

### `ContextSwitch` and `Cpu`

The scheduler asks `Cpu` to mask/restore IRQ state and `ContextSwitch` to save/restore opaque contexts. QEMU preserves the cooperative ABI's callee-saved GPRs and lower `d8`–`d15`. When a task is selected later, its suspended `context_switch` call returns into that same task. First dispatch instead consumes the seeded EL1 entry or EL0 ERET trampoline.

Every actual switch, including first dispatch and exit, consumes a `FnOnce(DispatchTarget)` callback before loading the selected context. A self-yield with no switch needs no callback. QEMU crosses an empty-root interval and completes local ASID-0 invalidation before installing a user root. The EL0 trampoline does not install its own root. See [HAL](hal.md) and [memory management](memory-management.md).

### The raw-pointer bridge

These unsafe free functions take a raw scheduler pointer; actual signatures also include the CPU and address-space activation callback. IPC wrappers additionally take distinct endpoint/queue/table pointers and IPC arguments.

| Function | Behavior |
|----------|----------|
| `start` | First dispatch through a temporary bootstrap context; non-returning. |
| `yield_now` | Re-enqueue current, select next/fallback, activate if needed and switch; NoCurrentTask is typed. |
| `task_exit_current` | Select and run next/fallback without re-enqueueing current; non-returning. |
| `ipc_send_and_yield` | Delivered wakes receiver and yields; Enqueued returns without switching. |
| `ipc_recv_and_yield` | Attempt receive; Pending blocks, dispatches, then collects on resume; Deadlock rolls back. |
| `start_prelude` | Private selection/state helper exercised by host tests. |

The HAL takes raw save and restore addresses formed without borrowing the array. The assembly consumes them before transfer, so a suspended call holds no slot reference. Both IPC bridges check the current registration before any queue mutation. Each helper materializes mutable references only inside bounded lexical blocks, ending before a switch. Debug entry checks diagnose null pointers before the first access. EL1 and EL0 registration reject a full queue before initializing the context. EL0 registration also checks the initial stack geometry in release. The pointer owners must supply valid, distinct storage and must not retain conflicting references. [UNSAFE-2026-0013/0014](../audits/unsafe-log.md) cover BSP pointer acquisition and momentary borrowing; Removed UNSAFE-2026-0012 records the earlier unsound receiver pattern. Existing Miri tests exercise host paths, not the complete assembly or all possible future interleavings.

`task_exit_current` abandons the exiting syscall frame and replaces current. The old slot remains `Retired`, retaining its Task, AS, table and frames. Unsupported EL0 exceptions take the compatibility panic path or the dedicated run-mode terminal stop. [Fault containment](security-model.md#fault-containment)

### Two-task dispatch trace

The EL1 bridge combines endpoint delivery and scheduling, while the v1 EL0 dispatcher calls bare IPC primitives and returns their outcomes.

```mermaid
sequenceDiagram
    participant A as Task A
    participant S as Scheduler bridge
    participant B as Blocked Task B
    A->>S: ipc_send_and_yield
    S->>S: deliver, mark B Ready
    Note over S: End momentary mutable borrows
    S->>S: enqueue A, select B, activate AS if needed
    S->>B: restore suspended context
    B->>B: collect RecvComplete
    Note over A: A resumes when later selected
```

In actual boot, B is registered before A, followed by EL0 hello and the separate idle fallback. A/B exchange one request/reply around hello's console/exit SVCs. Task B's final yield leaves Task A to print completion/elapsed and spin without yielding. [Fresh retained evidence](../analysis/reports/2026-10-13-t045-architecture-verification.md) confirms that composition, without proving all dispatch/error paths.

## C2 ownership inventory

| Storage or entry | Lifetime and access |
|---|---|
| `SCHED`, CPU/timer and GIC | Full affinity plus Entering claim for secondary initialization. One bank each, local witness for access. The banked timer/GIC use the executing CPU. Global distributor changes require CPU 0. |
| Ordinary and perf stacks, saved context pointers | One lifetime owner per stack. The raw bridge passes stable pointers, with no scheduler reference or guard live across transfer. Only a returning switch restores its saved mask. |
| Task and AS arenas, management table, bootstrap handle, PMM and MMU | CPU 0 only. Borrow arena and table before the bounded IRQ-masked PMM transaction. End the transaction before diagnostics or handoff. Seal all mappings before dispatch. |
| Endpoint arena, queues, A/B tables and handles | CPU 0 only. Exclusive transaction or the audited raw bridge. No switch with an outstanding borrow. |
| EL0 table, fallback and copy storage | Dedicated registered slot or typed empty fallback. Borrow checked against identity. Loader-owned pages retained through the last copy. The private paired perf caller has no task-control authority. |
| Image bytes, perf phase and timing counters | Immutable image data. Single-CPU perf counters do not participate in peer admission. |
| Console, boot clock, IRQ, panic and startup | CPU 0 owns output and time origin. Read only the local GIC from ordinary IRQ. Fatal diagnostics run masked. An Entering peer can complete local setup and publish before parking. See [boot](boot.md). |

## Invariants

- Under valid single-core registration, ready work takes precedence over the separate idle fallback.
- Running/queued tasks use Ready metadata; receive-blocked tasks name their endpoint.
- No live mutable scheduler/IPC reference spans the architectural switch.
- The next task's registered AS is active before user execution or resumed task memory access.
- Receive Deadlock restores scheduler state and the endpoint's pending-receive registration; it does not imply every API error leaves every backing array unchanged.
- Exit does not re-enqueue the exiting task; resource reclamation is a separate unimplemented lifecycle.

## Trade-offs

A non-yielding task starves the cooperative FIFO. The [pinned path](#pinned-preemptive-mode) rotates eligible EL0 tasks on each owner. Fixed arrays and scans bound metadata work but limit scale. Raw-pointer bridges avoid a borrow spanning a context switch and require disciplined trusted callers. The pinned scheduler validates each frozen identity. General loading and slot reuse require a separate lifecycle protocol.

## Open questions

The cooperative 4 KiB stacks retain the returning SVC budget. Preemptive execution uses separate 16 KiB stacks. Multiple waiters, migration and active object destruction remain outside the pinned workload. [Phase E](../roadmap/phases/phase-e.md) owns untrusted services.

## References

- [IPC](ipc.md), [exceptions](exceptions.md), [boot](boot.md), [task loader](task-loader.md).
- [Scheduler source and tests](../../kernel/src/sched/mod.rs), [BSP composition](../../bsp-qemu-virt/src/main.rs), [CPU context implementation](../../bsp-qemu-virt/src/cpu.rs).
- [ADR-0037](../decisions/0037-el0-entry-context.md) (cooperative entry, see [ADR-0052](../decisions/0052-pinned-preemption.md) for preemption), [ADR-0038](../decisions/0038-mmu-translate-and-user-access.md), [ADR-0031](../decisions/0031-initial-syscall-set.md).

## Revision notes

**2026-10-13 reconciliation.** The current body now describes the fallback, live EL0/AS bindings and non-reclaiming exit. The unchanged dated paragraph below is historical: its “body above is partially stale” observation referred to the document as it stood on 2026-05-06, not this refreshed body.


- **2026-05-06 — Idle dispatch shape changed by [ADR-0026](../decisions/0026-idle-dispatch-fallback.md); body above is partially stale.** The first end-to-end QEMU smoke surfaced an idle-dispatch hang inherited from T-007 / ADR-0022 Option A: round-robin FIFO selected idle ahead of a just-unblocked receiver. ADR-0026 supersedes ADR-0022's Option A with Option B — idle now lives in a dedicated `Scheduler::idle: Option<TaskHandle>` fallback slot, registered via [`register_idle`](../../kernel/src/sched/mod.rs) (not `add_task`). The dispatcher's chain is `ready.dequeue().or(s.idle)`; idle is consulted only when the ready queue is empty. T-014 implemented this fix; the post-fix smoke produces the full `tyrne: all tasks complete` trace at HEAD. The §"Idle task and structural non-emptiness" subsection above and lines like *"every `yield_now` that would otherwise see an empty queue instead dispatches idle"* describe ADR-0022's pre-fix shape; the *behaviour* described (idle fills the empty-queue gap, `SchedError::Deadlock` is a defensive return) still holds, but the *mechanism* is now the dispatcher's `or(s.idle)` chain rather than idle being a FIFO resident. ADR-0022's *typed-error* axis (Option G) is unchanged. See the [B1 smoke-regression mini-retro](../analysis/reviews/business-reviews/2026-05-06-B1-smoke-regression.md) for the incident report and ADR-0026 §Decision outcome's queue-state simulation table for the post-fix flow walkthrough.

## C3 interrupt boundary

The [IRQ qualification image](exceptions.md#dispatch-flow-irq-path) exercises complete asynchronous exception return on local stacks, without selecting work. At this boundary a parked bank is still reserved to its own CPU. Timer handling never enters the cooperative switch or retains a dynamic borrow across ERET.

## Pinned preemptive mode

The `preempt` image uses [ADR-0052](../decisions/0052-pinned-preemption.md). Its [fixed ready set](../../kernel/src/sched/pinned.rs) is local to one admitted affinity. A slot is Unused, Ready, Running, Blocked or Retired. Selection starts at the successor of the last running slot and visits at most the number of slots. Idle has no slot. Waking a running, retired, unknown or already ready task has no effect. There is no migration or reuse.

```mermaid
stateDiagram-v2
    [*] --> Ready
    Ready --> Running: select
    Running --> Ready: timer or explicit yield
    Running --> Running: ordinary returning SVC
    Running --> Blocked: explicit suspension
    Blocked --> Ready: owner accepts wake
    Running --> Retired: exit and seal
```

[Boot](../../bsp-qemu-virt/src/preempt.rs) checks the real Task, AS, code and stack identities. CPU 0 loads two independent counting programs and one mixed syscall program locally plus one counting program on each peer. At four CPUs the image uses six live user roots and the bootstrap slot. Each distinct table belongs to one bank and local index. Every startup bank becomes immutable or exclusively local before release. No task runs before the setup decision. Execution revalidates the frozen handles, assigned table and actual low root. A normal trap returns through the full run frame. Neither a borrow nor a lock crosses ERET.

The two counters advance at EL0 without yielding. Each task exits only after reaching 2^26. The third program yields, checks its result on resumption, verifies rejection of syscall zero and exits. The fixed examples check user register, vector, FP and thread state against distinct initial values at every transition. Only the user code's known outputs may change. The periodic local virtual timer rotates each resumable user once per eligible delivery. SVC work never resets an overdue timer.

On empty selection the owner activates the empty low root and enters a fresh masked EL1 continuation. The owner rechecks stop and readiness before DSB and WFI. IRQ delivery opens only on the stackless path after wake. The next masked poll rechecks work. PPI 27 stays enabled through idle until terminal stop. The observer verifies exit counts, switch order while both counters are runnable, overlapping counter advances, terminal acknowledgements and each vCPU's masked PC.

## Voluntary yield with pending IPC

In the [C4 image](ipc.md#pinned-cross-core-delivery) a receive returns Pending immediately. The voluntary yield saves success before selection. The protected queue inspection can defer this task only while a receive is waiting with no undrained delivery. The owner stores the version of that inspection in its local slot. The next actual tick or a changed version consumes the sample and wakes exactly once. A duplicate notification cannot switch or enqueue a second copy. An idle CPU polls under masks before WFI and again after delivery. A busy user can keep the remainder of its current slice.

The same-core variant places the two actors and one counter on CPU 0. On SMP the server alone owns CPU 1, the client and two counters share CPU 0 and additional CPUs run independent counters. Retirements retain the C3 identities and all backing. A completed workload requires every local exit with verified results and the expected transfer inventory. Temporary idle never counts as completion. The coordinator acquires every completion, checks sticky failure, releases normal stop and notifies other interfaces before stopping locally. The external verdict requires a stable, complete stopped set without even a late failure.
