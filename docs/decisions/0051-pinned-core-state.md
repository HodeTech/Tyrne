# 0051 — Pinned core state and retained task ownership

- **Status:** Proposed
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C technical decision delegated to Codex)

## Context

This files [ADR-C2-per-core-state](../roadmap/phases/phase-c.md#adr-c2-per-core-state).
[Secondary boot](0050-qemu-secondary-start.md) identifies up to four coherent QEMU CPUs. C1 permits only CPU 0 to access a scheduler. [The scheduler](../../kernel/src/sched/mod.rs) uses parallel slot arrays and raw stable table pointers. An unchecked index can confuse different generations. A valid tuple alone cannot keep an arena or a translated page alive. The retained bootstrap low root still maps kernel memory and must stay out of task execution.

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

1. Derive local access only from a valid full MPIDR affinity and configured membership. Before publication permit CPU 0 only. The configured count is immutable. Present bits are the low count bits. Online bits become the same mask only after successful C1 admission. Neither means remote task dispatch is permitted. No hotplug. Use a private non-Send, non-Sync access witness bound to the invoking CPU. Re-establish it at task and exception entry. No arbitrary index can select another CPU's storage.
2. Give each CPU one bank of scheduler state (current, ready, idle fallback and contexts), local timer/CPU and banked GIC interface. Initialize its own bank once under masks before publication. Reject overlap through checked local borrows. A peer creates an empty bank and records a distinct marker and initialization state before Ready. Only the C1 record and atomics are read remotely. Keep the initial scheduler and idle API. The only raw scheduler escape remains the [switch bridge](0021-raw-pointer-scheduler-ipc-bridge.md). End references before transfer. No IRQ may reenter local mutable state until C3 establishes a nonconflicting frame boundary.
3. Preserve the [scoped mask](0008-cpu-trait.md) and use no switching callback inside a guard. Its entry and restoration are compiler memory barriers. The returning cooperative switch retains a mask value in its own pinned context. First dispatch and exit abandon the outgoing frame with no guard to drop. Fresh EL1 enters masked and EL0 uses its own SPSR. The wait boundary also clobbers compiler memory. C3 owns the wake recheck before timer-backed sleep.
4. The console, boot clock, bootstrap handle and table, PMM, MMU handle, AS/Task/endpoint arenas, IPC queues, demo handles and tables, user and empty fallback tables are CPU 0 only. Image bytes are immutable. Raw task stacks have one lifetime owner per context. Perf counters, stacks and the paired private copy caller are reachable only on the one-core measurement path. Panic never takes a shared lock. A peer cannot print or enter the primary's syscall path. The CPU-local IRQ handler only reads its own published bank. Keep boot and park vectors separate.
5. CPU 0 alone assembles the loader transaction before peer start. Exclusively borrow private arena and table, then take the single nonblocking IRQ-masked PMM lock through preflight, commit or rollback. No nested shared lock, log, switch or wait inside. IPC runs as a private owner transaction with local reentry excluded. Future remote publication requires T-083. A concurrent host fixture must show one complete commit or unchanged participants on conflict or preflight failure.

### Identity and lifetime

- Reject occupied registration slots, duplicate table pointers and invalid user bindings before context mutation or enqueue. Idle is registered exactly once on a free slot. Retain the full generation-bearing handle. Resolve the current handle against its exact registration, Task arena entry, AS handle, live AS arena entry, nonempty window, unique table and installed root while interrupts exclude reentry. Keep scheduler and arena ownership through the last user copy and capability operation. The private empty fallback supplies no task authority when any check fails. Never return to a mismatched root.
- Choose bounded retention for SEC-T024-01 and SEC-T028-01. On exit invalidate the active scheduler binding before selecting the next task. Keep the slot occupied and its table identity reserved. No registration reuse, arena destruction, stack reuse, repeated task creation after boot, backing return or generation recycling in this boot. Fixed boot workloads register once within the existing 16 slots. The existing finite-generation contract is unchanged. A future reuse decision must first prove complete waiter/queue drain, suspended-frame lifetime, revocation and backing retirement.
- Enforce a one-way seal on the BSP's ordinary map/unmap paths before releasing a peer or dispatching a task, including perf. Only primary boot may edit a non-bootstrap root. The scratch range test and loader rollback finish before sealing. The image, user leaves and direct-map backing remain allocated, immutable in mapping and private to the assigned execution owner through copy and suspension. No published frame can reach a free path. T-084 owns a separately reviewed replacement before concurrent changes.

### Local translation switch

Keep ASID 0, coherent inner-shareable tables and the global high half. The [Arm TLB rules](https://support.arm.com/documentation/ddi0487/md/-Part-D-The-AArch64-System-Level-Architecture/-Chapter-D8-The-AArch64-Virtual-Memory-System-Architecture/-D8-16-Translation-Lookaside-Buffers) permit speculative refills. A flush while the outgoing root is still installed is insufficient. Follow the [Arm memory management guide](https://documentation-service.arm.com/static/68e680a2587fd957f5efd742?token=) for local invalidation, completion and instruction synchronization.

Keep execution, stack, vectors and data high and interrupts masked throughout. Reserve a permanent aligned zero L0 in the kernel image. Complete descriptor stores and outgoing accesses with DSB ISH. Install the empty root and synchronize with ISB before TLBI VMALLE1, DSB ISH and ISB. No valid low translation can refill in that interval. Install the incoming private root and clear EPD0 with ISB before any low use. For bootstrap, kernel and idle leave the empty root installed. Never reactivate the old identity mapping. Check the resulting TTBR0 and EPD0 state on real hardware paths. Missing AS handles halt before switching. An unchanged live AS needs no invalidation. Keep the assembly compiler memory clobber. This is a local context switch. Editing a valid descriptor or reclaiming shared backing still needs a separate protocol.

### Threat boundary

C2 introduces no untrusted code, kernel-write authority, executable upload or newly shared mutable task data. The trusted QEMU image and coarse kernel W+X blocks remain a documented limitation. Reassess reserved ADR-0034 in T-082 before enabling preemptive EL0 and file it before the first relevant new exposure. K3-4 remains whole-system fail-stop. A secondary initialization failure prevents admission and all successful peers stay parked. A primary fault cannot leave another mutator executing. Require a verified quiescence boundary before T-082 concurrent dispatch and IPI refinement in T-083. Phase E owns per-task supervision.

### Simulation

| Transition | Decision | Observable result | T-080 verification |
|---|---|---|---|
| 1. Invalid affinity or reentry | Reject before lending local state | Other banks unchanged | Concurrent host bank tests, guest markers |
| 2. Duplicate user table on another slot | Reject before context write | No second owner or enqueue | Registration and preflight tests |
| 3. Kernel to user | Cross the empty root, verify live root | Only current generation can dispatch | Linked activation sequence and SVC guest |
| 4. Missing generation or AS during a call | Select empty authority | No capability or copy effect | Stale Task, AS, window and fallback tests |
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

- [CPU context contract](0020-cpu-trait-v2-context-switch.md)
- [Backing ownership](0047-frame-provider-ownership-contract.md)
- [Preflight review](../analysis/reviews/business-reviews/2026-12-12-phase-c-preflight.md)
