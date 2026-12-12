# 0053 — Pinned cross-core IPC and GICv2 wakeup

- **Status:** Accepted
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C technical decision delegated to Codex)

## Context

This files [ADR-C4-cross-core-wakeup](../roadmap/phases/phase-c.md#adr-c4-cross-core-wakeup). [C3](0052-pinned-preemption.md) permits private mutable application state, fixed affinity and timer-backed idle. The [cooperative bridge](0021-raw-pointer-scheduler-ipc-bridge.md) may suspend an EL1 call. An EL0 receive instead returns a status and payload. A notification can arrive before the receiving user yields, while it runs, between a poll and WFI or with an SGI already pending.

This is the separate IPI operation anticipated by [ADR-0011](0011-irq-controller-trait.md). Keep its four object-safe methods and the C3 one-use acknowledgement. The QEMU board supplies the new directed operation. The cooperative, measurement, IRQ qualification and C3 scheduling images remain controls. This decision supersedes [ADR-0051](0051-pinned-core-state.md) only for a trusted GICD_SGIR write from another admitted CPU. Distributor initialization, routing changes and other global operations stay primary-only. Keep the [sealed mapping and lifetime rules](0051-pinned-core-state.md) until the C5 decision.

## Decision drivers

- Preserve the [syscall ABI](0030-syscall-abi.md), [outcomes](0031-initial-syscall-set.md), depth-one queue and precise capability ownership on rejection.
- Give every live receiver one trusted destination without remotely borrowing a task or running a peer's scheduler.
- Make delivery durable through coalescing, delayed interrupts, sleep and failure. Permit a bounded stop even if a failed CPU stranded a lock.

## Considered options

1. Keep the pinned local scheduler and one bounded, explicitly shared endpoint domain. Use a durable per-owner version and directed SGIs.
2. Hold a global scheduler and IPC lock while sending a synchronous reschedule request.
3. Poll for delivery on every periodic tick without sending an interrupt.

## Decision outcome

Choose option 1 for the opt-in QEMU run image. Keep the [SDK](../../userland/tyrne-user/src/lib.rs) wire contract intact. A successful send still returns Enqueued or Delivered. A receive returns Received or Pending immediately. A repeated receive during RecvWaiting still reports QueueFull. No SVC waits for a message, calls a remote scheduler, resumes a suspended Rust invocation or invents a new status. An explicit yield stores success first. If there is an outstanding receive and no available delivery for that owner, the scheduler can defer that yielding task until a matching publication or the next local tick, whichever comes first. Pending alone leaves it runnable. This is bounded scheduling of a voluntary yield on both one and multiple CPUs. The SDK currently exposes console and exit wrappers only. The private programs use the existing register ABI directly. ADR-0031’s cooperative yield implementation stays in the compatibility path. In the C4 image, including its one-core variant, C3 selection replaces that implementation and a valid caller still observes Ok before retrying receive, possibly after a slice. Every ordinary scheduled image keeps its periodic timer. The timer-free proof below is a restricted test with a designated sender and independent deadline.

### Ownership and commit

CPU 0 constructs disjoint tables and a single [pinned IPC domain](../../kernel/src/ipc/pinned.rs) before C1 release. Each direction gets a distinct endpoint. Bind a live endpoint generation to the exact receiver Task generation and affinity. The immutable routing table maps that identity to a unique local registration index. No remote address, table reference or user-selected CPU is a route. Exclude migration, hotplug, slot reuse, duplicate or transferable receive rights and access through the cooperative bridge. A successful boot grant installs only SEND or RECV on that channel. Failed boot construction quarantines all partial state and never releases the run.

Reassess [ADR-0023](0023-cross-table-capability-revocation-policy.md) here. Enforce a closed boot inventory. Start with empty task tables. The only transferable grant is one isolated root naming the initiating Task with exactly TRANSFER. Check kind, rights, owner and distinct slots before release. Admit no capability creation, copy or derivation syscall, service or alternate insertion path. The ordinary grant pairs themselves cannot be moved. Verify a rejected attempt to move a channel and preservation of the ticket, including after QueueFull. It has no delegating parent, descendant, sender reclaim expectation or service relationship. The recipient may return it in the reply. Only the current holder can offer it again. The receiver gets a fresh local root. There is no driver or new threat assumption requiring cross-table revocation. Keep the reservation and require its resolution before a grant needing clawback.

Before first release with grants, revisit [the current threat assessment](../architecture/security-model.md) and reserved ADR-0034 against the actual programs, all capability effects, privileged writes and retained references. Approval remains limited to the fixed trusted QEMU workload with no privileged write primitive exposed, no new loader trust and no writable kernel mapping accessible to users.

Acquire in order under all masks. First take only the executing CPU's local state and needed table, then the [IRQ lock](../../kernel/src/sync.rs) for the endpoint domain. Before competing for that lock, resolve the caller-local endpoint handle, kind and rights, then the optional transfer handle and TRANSFER right in ABI order. Reject any locally decidable error through the original typed return without contending. Preserve the exclusive table borrow. Check the shared live assignment, queue and delivery conditions only under exclusion. Only a successful lock acquisition may touch the domain. Retry Busy outside that lock under a finite iteration and counter budget, observing sticky stop between attempts. Exhaustion is a terminal internal failure, never a fabricated user error. Only send, receive, yield eligibility, cancellation and exit retirement need the shared domain. Keep decoding of other calls, console output, notification MMIO, root switches, scheduler transfers and waiting outside it. A normal transaction may release the domain only after restoring its invariants. Fatal abandonment must strand any interrupted lock forever without running a destructor, even between capability extraction and queue installation. Exit seals the exact receiver's registrations in one transaction before making its slot permanently retired. Drop all guards before ERET. Interrupt completion and terminal paths never acquire this lock.

Validate endpoint, rights, transfer, live assignment, receiver capacity and queue state in the existing operation-specific order. Preserve [C3's cancellation and retirement rules](0052-pinned-preemption.md#selection-ipc-and-stop). Under exclusion, commit ownership to the endpoint on send and to the receiver on collection. A full receiver table leaves the delivery collectable. Failed operations do not advance the wake version. The successful state transition is the linearization point. A committed send resolves its trusted target and release-publishes the next version for that exact slot before releasing the domain. Serialize version writers under the same lock. Refuse wrap by terminal stop without recovery or reuse. Send a remote interrupt only after unlocking. A terminal failure after commit never returns ownership to a sender or retries the transfer.

### Selection and sleep

When a yielding task is eligible for deferral, inspect its assigned queues and sample its current publication version under the same lock. Any undrained delivery for the owner prevents deferral. On this image no outstanding wait is canceled independently of its owning task. Exit cancels and seals under the same exclusion. A future asynchronous cancellation would require its own publication and is excluded. Retain the exact owner's slot and version locally. After unlock finish the local transition. A single owner changes Blocked to Ready once if the acquired version differs or a real local timer expires. Clear the deferred state on that transition. Never wake a retired, different or already runnable slot. Only the full binding authorizes receive, cancellation and final collection. One notification can cover multiple deliveries. A stale interrupt cannot complete a wait by itself.

Before selecting from idle, and at masked scheduling boundaries, acquire publications and recheck stop. Work committed before the yield check is visible in the protected queues. Work committed later changes the sampled version even if notification overtakes local suspension. A same-core sender reaches a local safe point without a self-IPI. A remote sender completes publication before MMIO. If the final masked poll misses it, an enabled pending SGI wakes WFI. Deliver only at the stackless C3 boundary, complete the interrupt, remask and recheck before sleeping again. A busy user can finish its current slice. The next scheduling boundary must see published work. Never infer delivery count, authority or memory ordering from an interrupt count or a spurious IAR.

### Transport and stop

Reserve SGIs 1 for work, 2 for stop and 3 for transport qualification. Reserve 4 for a separately reviewed C5 protocol. Do not send other IDs. Require the [C1 topology](0050-qemu-secondary-start.md) and additionally verify each SMP target byte equals its one-hot affinity bit before release. Reject invalid, offline or self destinations before any directed write. A single CPU needs no SGI. Use GICD_SGIR at offset 0xF00, explicit target-list mode, the verified interface bits in 23:16 and the ID in 3:0. Use the high Device mapping, compiler-visible DSB SY before the volatile write and completion barrier after. For stop alone permit the exact admitted set minus self in one write. The immutable admitted mask counts powered, initialized interfaces through terminal park. A stopped CPU cannot resume.

During C1 local initialization, configure enabled, priority-admitted Group 0 SGIs on the stated secure-off board. Explicitly enable and verify the three lines, priority mask and interface control before setup-ready. A mismatch prevents execution. CPU 0 must validate the target mapping before publishing the C3 setup release. Only this release permits stop notification. Before it, peers remain masked and no application may execute. After it, all interfaces are addressed by the admitted mask even if a CPU is still in masked setup. Polling setup must observe sticky failure independently of SGI delivery. Preserve the original setup cutoff, including failure after the decision but before its publication. No work or probe may be sent before acquiring Execute. These admission checks also apply to the stackless stop tail, using the immutable published count and physical affinity.

Read IAR once. Separate logical INTID from SGI source bits 12:10. Consume the original controller token on that CPU and write the entire value to EOIR exactly once before acting on a signal. Verify that each incoming source belongs to the admitted set and differs from this executing owner. Reject unexpected lines and invalid sources after real completion. A stop interrupt must correspond to an acquired sticky failure or normal stop request. Special IDs 1020–1023 still have no EOI. Real timer delivery retains C3 source handling. An SGI cannot consume a tick or change its deadline. Use explicit acquires for application state after completion.

Keep C3 sticky failure, per-CPU cause and complete stopped-set requirements. Before setup release there is no executing peer application. After validated release a panic, unexpected exception or new fatal error publishes failure and signals all other admitted CPUs without stack access or a lock. A normal controller stop requires a separate monotone completion report from each admitted owner. Each report follows all expected local task exits, permanent retirement of their registrations and verification of the expected IPC results and transfer ownership. CPU 0 must acquire all of them and recheck failure. Temporary idle, a blocked task or an earlier idle observation can never authorize completion. Distinguish these reports from stopped acknowledgements. Publish the separate normal stop request before its notification. The initiating CPU goes directly to the local stop tail, without sleeping or expecting a self-interrupt. A stop pending during the initial empty-IAR check is completed as a real interrupt and routed directly to the observer stop tail without overwriting the peer cause. A peer observing stop abandons or finishes its bounded transaction, never tries to recover a failed owner's state and acknowledges only after its last application access. Do not issue recursive notifications merely for observing failure. An incomplete set is terminal failure at the observer deadline.

A normal stop request is provisional. A peer can fail after CPU 0 requests stop and before acknowledging it, including during interrupt completion. The final observer must acquire the entire stopped set, then recheck sticky failure and the normal stop request. A coherent terminal snapshot of all paused vCPUs and stable observation words after the last acknowledgement is the QEMU equivalent. Only a complete set with normal stop requested, no failure, no fault cause and the expected completed workload permits success. Failure always wins if both requests are present. Test a new failure during normal stop with a complete set and require rejection. Never reclaim abandoned storage. No formatting, peer UART access, capability values or payloads in diagnostics.

### Verification boundary

Exercise healthy contention, malformed calls without lock acquisition, and idle before eventual completion. Compare live one-core and cross-core EL0 request/reply and transfer ownership. Require an actual work IRQ while executing user code and a separate proof at masked WFI. In a disposable run only, disable the destination timer under masks before its last idle recheck, prove sleep before publication, observe work completion, and restore a fresh local deadline before normal scheduling resumes. Drain any qualification signals first. Correlate the final masked poll, observed sleep, committed version, source, target, full IAR/EOIR and exact resumed binding. Reject unrelated wakes. Withhold that notification after the identical commit in a negative control and require no receiver progress. Repeat stop from a panic inside the shared transaction and from an unexpected exception with a sleeping timer-disabled peer. Require real ID 2 completion with the correct source on that peer and complete stopped words. Withhold the stop SGI and require that peer to stay asleep with an incomplete stopped set. Inject stop after commit before work notification, and serialize both orderings of concurrent retirement and send in host tests. Also exercise a contending owner observing failure without obtaining the abandoned lock. Reject a withheld acknowledgement. Preserve the independent observer deadline even with no usable timer.

### Simulation

| Pre-state | Action | Post-state and observable result |
|---|---|---|
| 1. Receiver running, empty endpoint | Receive Pending, then yield with version V | Save the complete result, defer only a matching waiter, select another task or idle |
| 2. Delivery before suspension or between poll and WFI | Sender commits transfer, publishes V+1, unlocks and signals | Protected delivery or version change prevents lost work, one owner resumes once |
| 3. Repeated sends, full table or stale identity | Reject, cancel with exact identity or retry collection after freeing space | No extraction on rejection, committed payload stays owned until one successful receive |
| 4. Sleeping target, multiple SGI sources | Complete banked IAR and EOIR pairs, recheck publication | Work survives coalescing, no timer rescue in the private proof, no EOI on a special ID |
| 5. Fault while owning shared state | Publish sticky cause and direct stop without taking a lock | No recovery, each owner reports once, missing acknowledgement forbids success |

### Dependency chain

1. [T-079](../analysis/tasks/phase-c/T-079-start-secondary-cores.md) supplies validated CPU interfaces and the admission decision.
2. [T-081](../analysis/tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) supplies full interrupt entry and exact token completion.
3. [T-082](../analysis/tasks/phase-c/T-082-enable-preemptive-scheduling.md) supplies retained registrations, the IPC domain, stable return frames and stop.
4. [T-083](../analysis/tasks/phase-c/T-083-implement-cross-core-ipc.md) implements and verifies all five rows. [T-084](../analysis/tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) owns any live mapping change.

## Consequences

### Positive

Receive semantics stay visible to userspace. No foreign ready-queue mutation or acknowledgement wait is required. One domain preserves the existing depth-one state machine.

### Negative

A busy domain serializes IPC. Extreme contention may terminate this fixed system. A failed owner can permanently strand the domain. Progress depends on the stated board, timer and SGI contracts.

### Neutral

This decision adds no general service manager, scalable queue or hardware claim. The test harness must pair owner progress with actual interrupt evidence and retain bounded rejection controls.

## Pros and cons of the options

### Option 1

- Pro — Stable identity and explicit publication make sleep races testable.
- Con — Pinned placement and a shared IPC lock restrict scaling.

### Option 2

- Pro — A global queue can simplify global placement.
- Con — A waiter can hold the very lock a remote scheduler needs to complete the request.

### Option 3

- Pro — No directed controller operation.
- Con — A core with a disabled timer can sleep indefinitely despite committed work.

## References

- [Arm GICv2 architecture, implementation choices for enabling SGIs](https://documentation-service.arm.com/static/5f8ff196f86e16515cdbf969#page=40)
- [Arm GICv2 architecture, SGI acknowledgement and source](https://documentation-service.arm.com/static/5f8ff196f86e16515cdbf969#page=41)
- [Arm GICD_SGIR target fields](https://documentation-service.arm.com/static/5f8ff196f86e16515cdbf969#page=113)
- [Arm interrupt masking and WFI](https://documentation-service.arm.com/static/5ed6547eca06a95ce53f9321#page=7)
- [Phase C delivery and independent review](0049-phase-c-reviewed-delivery.md)
