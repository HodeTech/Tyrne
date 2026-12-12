# 0051 — Pinned core state and retained task ownership

- **Status:** Superseded by 0054 (isolated shared trees only, 0053 for admitted SGIR writes)
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C technical decision delegated to Codex)

> **Partially superseded by [ADR-0053](0053-cross-core-ipc.md) (2026-12-12).** The reviewed QEMU IPC transport may issue a directed SGIR write from an admitted peer. Global controller setup and all other global distributor operations remain primary-only. The original decision is preserved below.

> **Partially superseded by [ADR-0054](0054-shared-translation-completion.md) (2026-12-12).** All admitted CPUs may enter the isolated memory domain. Only its authorized closed writer may change or reclaim these trees. This exception does not relax the sealed task contract or the earlier SGIR amendment.

## Context

This files [ADR-C2-per-core-state](../roadmap/phases/phase-c.md#adr-c2-per-core-state).
[Secondary boot](0050-qemu-secondary-start.md) identifies up to four coherent QEMU CPUs. C1 permits only CPU 0 to access a scheduler. [The scheduler](../../kernel/src/sched/mod.rs) uses parallel slot arrays and raw stable table pointers. An unchecked index can confuse different generations. A valid tuple alone cannot keep an arena or a translated page alive. The retained bootstrap low root still maps kernel memory and must stay out of task execution.

This ADR supersedes [ADR-0028](0028-address-space-data-structure.md) only for the steady-state QEMU activation sequence and [ADR-0030](0030-syscall-abi.md) only for the BSP binding preconditions. Their AS objects, capability checks and wire ABI stand. The earlier implementation installed the incoming root while old same-ASID translations could still be cached. Use an empty-root interval to separate those regimes. Flushing before replacing the outgoing root would instead permit speculative refill. Treating an unverified execution context as a recoverable missing authority could return to user code under the wrong mapping.

## Decision drivers

- Keep a statically bounded, heap-free machine with no migration, no lock held over a switch and no extra user authority.
- Validate actual TTBR0 and ASID-0 transitions before enabling concurrency. Preserve TTBR1 kernel reachability.
- Keep the existing task capacity, one-core benchmark and object-safe CPU trait.

## Considered options

1. Checked full-affinity indexing with pinned queues and retained registrations.
2. TPIDR_EL1 pointers to per-CPU heaps, with a migratable shared task registry and reference-counted retirement.
3. A single globally locked scheduler with a distributed switch handshake.

## Decision outcome

Choose option 1. C2 initializes isolated local state on each CPU. Only CPU 0 executes tasks until the C3 dispatch gate. No second user image, new authority, periodic delivery or remote mutation is enabled by this decision.

### Ownership and publication

#### Membership

Derive local access only from a valid full MPIDR affinity and configured membership. Before release publication of the configured count permit CPU 0 only. The configured count is immutable. After acquiring that count but before online admission, a peer must also hold its exact Entering slot from the bounded C1 claim. Its only permitted bank operations then are one-shot initialization and a local self-check before Ready. No normal access follows Ready on a peer in C2. A failed admission leaves the online mask empty. The isolated perf image checks the physical count is one and uses local present and online masks of one after its boot initialization, leaving the C1 rendezvous unused.

Present bits are the low count bits. Online bits become the same mask only after successful C1 admission. Neither means remote task dispatch is permitted. No hotplug. Use a private non-Send, non-Sync access witness bound to the invoking CPU. Re-establish it at task and exception entry. No arbitrary index can select another CPU's storage.

#### Bank access

Give each CPU one bank of scheduler state (current, ready, idle fallback and contexts), local timer/CPU and banked GIC interface. Initialize its own bank once under masks before publication. Tie bank references and checked borrows to the local witness lifetime. Reject overlap before mutation. Only CPU 0 may use the global distributor operations. A peer uses only its bank with the configured MMIO alias.

A witness lifetime does not make an immutable Sync handle non-transferable. CPU and GIC handles are stateless with respect to bank selection. Their fixed aliases and uniform clock frequency describe the board. Banked instructions always target the executing CPU. A handle confers no access to another bank. Enforce the primary check inside global distributor operations. Never lend mutable state or a transferable raw pointer to a remote caller.

A peer creates an empty bank and records a distinct marker and initialization state before Ready. Only the C1 record and atomics are read remotely. Keep the initial scheduler and idle API. The only raw scheduler escape remains the [switch bridge](0021-raw-pointer-scheduler-ipc-bridge.md). End references before transfer. No IRQ may reenter local mutable state until C3 establishes a nonconflicting frame boundary.

#### Local masking

Preserve the [scoped mask](0008-cpu-trait.md) and use no switching callback inside a guard. Its entry and restoration are compiler memory barriers. The returning cooperative switch retains a mask value in its own pinned context. First dispatch and exit abandon the outgoing frame with no guard to drop. Fresh EL1 enters masked and EL0 uses its own SPSR. The wait boundary also clobbers compiler memory. C3 owns the wake recheck before timer-backed sleep.

#### Primary state

The console, boot clock, bootstrap handle and table, PMM, MMU handle, AS/Task/endpoint arenas, IPC queues, demo handles and tables, user and empty fallback tables are CPU 0 only. Image bytes are immutable. Raw task stacks have one lifetime owner per context. Perf counters, stacks and the paired private copy caller are reachable only on the one-core measurement path. Panic never takes a shared lock. A peer cannot print or enter the primary's syscall path. The CPU-local IRQ handler only reads its own published bank. Keep boot and park vectors separate.

#### Transactions

CPU 0 alone assembles the loader transaction before peer start. Exclusively borrow private arena and table, then take the single nonblocking IRQ-masked PMM lock through preflight, commit or rollback. No nested shared lock, log, switch or wait inside. In ordinary and perf boot the image load (frames, AS and management capability), Task creation (object and management capability) and registration (context, binding and queue) are separate stages. A conflict or preflight failure must leave participants unchanged. On post-allocation failure quarantine all unpublished state that could not be undone and terminate the masked boot before dispatch or any retry. Completed earlier stages stay private and unreachable by any running task. In particular, the [image rollback](../../kernel/src/obj/task_loader.rs) attempts leaf unmap, invalidation and free plus capability removal. Undo errors can leave residual state. The AS arena entry, L0 and intermediate tables can remain allocated. This is bounded to one failed boot attempt. Verify the forced failure after a first successful mapping, including leaf accounting, terminal disposition and retained resources. T-084 owns the completion protocol for returning any such backing to service. IPC runs as a private owner transaction with local reentry excluded. Future remote publication requires T-083. A concurrent host fixture must show one complete commit or unchanged participants on conflict or preflight failure.

### Identity and lifetime

Reject occupied registration slots, duplicate table pointers, shared user roots and invalid user bindings before context mutation or enqueue. Idle is registered exactly once on a free slot. Retain the full generation-bearing handle. Validate generation and live state before every dequeue-to-context handoff, including idle and wake. A retired registration cannot become Ready. Resolve the current handle against its exact registration, Task arena entry, AS handle, live AS arena entry, nonempty window, unique table and installed root while interrupts exclude reentry. Keep scheduler and arena ownership through the last user copy and capability operation.

Distinguish two failure classes. A valid execution identity and root with missing authority (table or window) can dispatch only through the empty fallback. Preserve `NoCurrentTask` for its task control calls and existing capability failures for data operations. A missing, stale or retired task, stale AS, mismatched handle or unverifiable root is a fatal execution invariant. Stop before any dispatch or ERET, even for a syscall that needs no table. No mismatched user frame may resume.

The retained table pointer serves only as an opaque identity. Compare it with the expected stable slot and obtain a checked mutable borrow from the slot itself for each use. Never convert the recorded pointer to a reference. Reject a conflicting ordinary or nested borrow before touching the queue or capabilities, and test unchanged participants on that path. The private perf copy caller uses its own storage. On a yielding syscall retain only the expected identity across the switch and revalidate it and the actual translation regime before return.

Choose bounded retention for SEC-T024-01 and SEC-T028-01. On exit invalidate the active scheduler binding before selecting the next task. Keep the slot occupied and its table identity reserved. For published tasks there is no registration reuse, arena destruction, stack reuse, repeated task creation after boot, backing return or generation recycling in this boot. Fixed boot workloads register once within the existing 16 slots. Rollback of unpublished tentative objects may advance their arena generation. The existing finite-generation contract is unchanged. A future reuse decision must first prove complete waiter/queue drain, suspended-frame lifetime, revocation and backing retirement.

Enforce a one-way seal at the common BSP map/unmap boundary for every driver instance, including copies and fresh constructors. Seal before releasing a peer or dispatching any task, including perf. Only primary boot may edit a non-bootstrap root. The scratch range test and loader rollback finish before sealing. The image, user leaves and direct-map backing remain allocated, immutable in mapping and private to the assigned execution owner through copy and suspension. No published frame can reach a free path. T-084 owns a separately reviewed replacement before concurrent changes.

### Local translation switch

Keep ASID 0, TTBR0.CnP zero, TCR.A1 zero, coherent inner-shareable tables and the global high half. The [Arm TLB rules](https://support.arm.com/documentation/ddi0487/md/-Part-D-The-AArch64-System-Level-Architecture/-Chapter-D8-The-AArch64-Virtual-Memory-System-Architecture/-D8-16-Translation-Lookaside-Buffers) permit speculative refills. A flush while the outgoing root is still installed is insufficient. Follow the [Arm memory management guide](https://documentation-service.arm.com/static/68e680a2587fd957f5efd742?token=) for local invalidation, completion and instruction synchronization.

Every post-bootstrap activation goes through one CPU 0 and DAIF-masked writer, including copied or freshly constructed MMU drivers. Require all masks, reject the protected bootstrap span as a requested root and expose the empty-root operation only through a dedicated kernel path. The caller translates the bootstrap task handle to that path. C3 must review this CPU 0 gate before any peer root switch.

Keep execution, stack, vectors and data high and interrupts masked throughout. Reserve a permanent aligned zero L0 in the linker-protected bootstrap table span. Exclude it from PMM allocation and reject it as an edit target, intermediate provider frame or leaf alias. Complete descriptor stores and outgoing accesses with DSB ISH. Install the empty root and synchronize with ISB before TLBI VMALLE1, DSB ISH and ISB. No valid low translation can refill in that interval. Install the incoming private root and clear EPD0 with ISB before any low use.

C1 reports remain TTBR0 zero with EPD0 set, including parked peers. On first dispatch after admission (also on isolated perf dispatch) replace the bootstrap handle's activation with the empty root. For kernel and idle keep that empty root with EPD0 clear. User dispatch installs its private root with EPD0 clear. The bootstrap handle in a kernel Task is an identity for this policy and confers no right to activate its low mappings. Never reactivate the old identity mapping.

Check the resulting TTBR0 and EPD0 state on the actual guest paths before entering EL0 and before user dispatch or return. Missing AS handles halt before switching. No distinct registered tasks share a user root. The only unchanged-root fast path between different tasks is kernel to kernel on the empty root, with the initial check valid until the next activation because no other code may write TTBR0. A no-switch EL0 return checks the actual root again.

Exercise a wrong-root rejection on a controlled guest before a harmless SVC could return. Separately alternate two private roots with different physical values at the same VA, check the actual load and check translation denial on the empty root. Retain both trees until the switch back and invalidation complete. The ordinary guest witnesses exit to a kernel task. A private guest fixture must exercise cooperative user yield and resume. Idle selection and retirement use host controls here. T-082 owns the real interrupt-backed idle wake. Keep the assembly compiler memory clobber. This is a local context switch. Editing a valid descriptor or reclaiming shared backing still needs a separate protocol.

### Threat boundary

C2 introduces no untrusted code, kernel-write authority, executable upload or newly shared mutable task data. The trusted QEMU image and coarse kernel W+X blocks remain a documented limitation. Reassess reserved ADR-0034 in T-082 before enabling preemptive EL0 and file it before the first relevant new exposure.

K3-4 retains whole-system fail-stop for task execution. Mask DAIF at every local fatal and panic entry before diagnostics. A secondary initialization failure prevents admission. If the primary stops during startup, an Entering peer can finish only its bounded local setup and one-way report publication, then park. It cannot dispatch or mutate shared task objects. After admission all peers are parked, so a primary fault leaves no other task mutator executing.

Require a verified quiescence boundary before T-082 concurrent dispatch and IPI refinement in T-083. Phase E owns per-task supervision.

### Simulation

| Transition | Decision | Observable result | T-080 verification |
|---|---|---|---|
| 1. Invalid affinity, wrong phase or reentry | Reject before lending local state | Other banks unchanged | Concurrent bank and failed admission tests, guest markers |
| 2. Duplicate user table on another slot | Reject before context write | No second owner or enqueue | Registration and preflight tests |
| 3. Kernel to user | Cross the empty root, verify live root | Only current generation can dispatch | Linked activation sequence and SVC guest |
| 4. Missing authority or stale execution identity | Empty authority only for a verified task and root, otherwise stop | No capability or copy effect | Stale Task, AS, window, fallback tests and mismatch guest |
| 5. Exit to kernel or idle | Retire binding, retain owner and backing | No old guard restore or slot reuse | Exit test, guest root checks and audit |

### Dependency chain

1. [T-079](../analysis/tasks/phase-c/T-079-start-secondary-cores.md) establishes bounded admission and masked peers.
2. [T-080](../analysis/tasks/phase-c/T-080-establish-per-core-task-ownership.md) implements this decision, host/Miri checks, linked activation and guest observations.
3. [T-081](../analysis/tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) verifies the interrupt path before [T-082](../analysis/tasks/phase-c/T-082-enable-preemptive-scheduling.md) may dispatch peers.
4. [T-083](../analysis/tasks/phase-c/T-083-implement-cross-core-ipc.md) and [T-084](../analysis/tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) replace private communication and frozen mappings only within their respective reviewed scopes.

## Consequences

### Positive

The ownership check is local, time bounded and independent of another core's scheduling progress. Pinned identities keep pending copies and suspended frames valid.

### Negative

Four scheduler banks cost static memory. Every different root incurs a local full invalidation. Exited slots cannot be reused. This choice is unsuitable for an unbounded service supervisor.

### Neutral

The external syscall ABI and boot-image trust model remain unchanged.

## Pros and cons of the options

### Option 1

- Pro — A bounded allocator and immutable membership permit direct checks without a cross-core borrow.
- Con — Idle capacity cannot be reassigned through migration.

### Option 2

- Pro — Fast direct lookup and dynamic reclamation can support longer-lived workloads.
- Con — Requires protected pointer lifetime at every entry and a new grace-period mechanism.

### Option 3

- Pro — A single ordering point simplifies global ready selection.
- Con — A failing owner can block unrelated CPUs and raw context transfers still require an ownership handoff.

## References

- [Earlier activation protocol](0028-address-space-data-structure.md)
- [Earlier BSP caller selection and preserved ABI](0030-syscall-abi.md)

- [CPU context contract](0020-cpu-trait-v2-context-switch.md)
- [Backing ownership](0047-frame-provider-ownership-contract.md)
- [Preflight review](../analysis/reviews/business-reviews/2026-12-12-phase-c-preflight.md)
- [Trusted Firmware RMM discussion of Arm rule RFVQCK](https://rmm.docs.trustedfirmware.org/en/latest/design/el0-app-tlb-asid.html). The conflict concern is shared. Its EL2 and ASID choices differ from this EL1 design.
