# 0052 — Pinned round-robin scheduling and bounded interrupt entry

- **Status:** Accepted
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C technical decision delegated to Codex)

## Context

This files [ADR-C3-scheduler-topology](../roadmap/phases/phase-c.md#adr-c3-scheduler-topology).
[Admission](0050-qemu-secondary-start.md) and [pinned state](0051-pinned-core-state.md) leave peers parked and the primary cooperative. Neither an ABI call boundary nor the synchronous [SVC spill](0048-svc-fp-state-preservation.md) protects a task interrupted at an arbitrary instruction. The [current vector table](../../bsp-qemu-virt/src/vectors.s) has no supported lower-EL IRQ. C4 requires a stable destination even while idle.

This is the C3 extension anticipated by [ADR-0037](0037-el0-entry-context.md). Keep the masked cooperative first-entry trampoline, [context ABI](0020-cpu-trait-v2-context-switch.md), C1 park and C2 primary-only writer for the compatibility and measurement paths. Introduce an explicit post-admission run mode with its own complete exception return and local activation authority. No preemptive CPU may enter the cooperative scheduler or its raw switch. All modes retain the board, image trust, full-generation binding and no-reuse constraints. No change to the [v1 syscall numbers or results](0031-initial-syscall-set.md).

This ADR supersedes [ADR-0011](0011-irq-controller-trait.md) only for the acknowledgement and completion value. An interrupt number cannot represent both the decoded line and the original acknowledgement of a GICv2 SGI. Preserve the object-safe four-method split. Keep the cooperative scope of [ADR-0037](0037-el0-entry-context.md) and supersede its proposed trampoline reuse only for preemptive first entry. The run mode needs the complete initialized frame at first entry, including a checked per-CPU SP_EL1.

## Decision drivers

- Bound interrupt work, disallow nesting and keep Rust borrows out of every transfer.
- Preserve the interrupted architectural state even when the kernel compiler uses FP/SIMD.
- Keep tasks and ready queues local so a future remote sender can wake a stable owner.
- Preserve independent evidence for compatibility, IRQ delivery, concurrent progress, idle wake and failure.

## Considered options

1. Pinned per-CPU round robin with a complete return frame, EL0 preemption and masked EL1 safe points.
2. Migratable global FIFO with kernel preemption at arbitrary instructions.
3. Retain cooperative switching and use the timer to set a flag polled by userspace.

## Decision outcome

Choose option 1. Use the existing QEMU virt GICv2 Cortex-A72 profile and immutable one-to-four CPU membership. Keep the ordinary demo and perf workload as independent compatibility controls. The BSP selects the IRQ qualification image explicitly for T-081 and the preemptive runtime explicitly for T-082. They are incompatible with each other and with range, bad-token and perf fixtures. Console builds must work in both. Neither instrumentation nor UART may supply scheduling progress.

### Admission and ownership

All post-admission paths still pass C1. A claimed peer publishes Ready as its final access to the report. Only a separate release from CPU 0 after successful complete admission, validation and publication of immutable boot inputs permits it to leave its masked wait. Use a release store, DSB SY to complete it before SEV and an acquire recheck loop around WFE. This covers release before the first wait and avoids consuming an event while the associated store is still outstanding. A failed launch never releases a peer. Validate full affinity, membership, local ownership and phase before borrowing initialized banks. Install run vectors and a known aligned exception stack before unmasking. Keep TPIDR_EL1 privileged and core-specific. A user thread ID is never a bank selector.

The first release authorizes masked setup only. Before any CPU may unmask, run a task or start its register fixture, each participant installs run vectors, its stack, timer access controls and local failure handling. T-082 installs the stop path at this point. Each CPU publishes setup-ready with a release store and polls with both a counter deadline and a bounded iteration count. No WFE in this deadline-bearing wait. A trap in the old park vectors cannot publish setup-ready.

Use the [C1 admission rule](0050-qemu-secondary-start.md) again with separate storage. CPU 0 is the only writer of the terminal setup phase. All failures, including peer timeouts after setup-ready, release-store one to the **same** sticky failure word and enter the terminal path. Nobody clears that word. CPU 0 first acquires all setup-ready reports. Missing reports at the bound abort. Its final acquire of the sticky word after collecting the complete set is the decision point. An observed failure selects Aborted. Order failures by that atomic observation, without inferring visibility from host timestamps. A successful zero observation commits Execute, which CPU 0 release-publishes for all waiters. A failure ordered after the observation, even before visible publication of Execute, is a run failure. No late report or timeout can independently change the committed decision. Every CPU acquires Execute and rechecks that same sticky word before the earliest of first unmask, fixture execution, task dispatch or ERET. This includes direct EL1 paths. Detecting a post-cutoff failure triggers terminal stop and invalidates the run, even if another CPU already passed its last check. Only T-082 claims quiescence and it requires the complete stopped set. Test missing and late reports, plus failures after Ready immediately before and immediately after the cutoff, including the gap before publication.

T-081 exercises no scheduling. Each CPU owns its timer, test context, stack and counters. Only immutable inputs, one-writer release/acquire reports, the setup decisions and the common write-one failure word cross CPUs. Observe repeated EL1h interrupts on each participating CPU and repeated EL0t interrupts on the primary under a real sealed task TTBR0. The trusted instruction loop requires no capability, pointer argument or syscall. A failing core masks, sets the sticky word and stops locally without entering application state. The coordinator must acquire and check that word after collecting every terminal report. A failure on either side of the cutoff invalidates the fixture. A success report is the final action before a masked park. The host rejects missing reports, failed terminal state and any unexpected exception. A bounded coordinator and an independent host timeout reject missing or incomplete reports.

T-082 preallocates all tasks on CPU 0 under C2's exclusive loader transaction, validates uniqueness of table, Task, stack and physical root, then freezes the arenas and backing before admission. Transfer unique ownership of each live binding to exactly one CPU before its first dispatch. Publish immutable snapshots only for immutable data whose owners remain pinned. Never export a RefCell reference or raw table pointer to a peer. Check the full Task and AS generations, assigned owner, registered window, table identity and actual root throughout dispatch and before user return. Hold local borrows through the last copy or capability commit. Unverifiable execution stops, verified missing authority gets the C2 empty fallback. Keep the paired perf caller separate. Only CPU 0 may access the PL011 and own a diagnostic console grant. A peer uses private empty fallback storage, no console grant and an inert console implementation for the dispatch interface. No shared UART access from peer or normal IRQ code. CPU 0 alone may initialize or edit tables. Only the owning CPU may install its admitted, frozen root after a masked local check. Use the C2 empty L0, local VMALLE1 completion and register readback on every root change. Peers never initialize a new mapping. Keep all registrations, including terminated tasks, allocated through the end of boot. No migration, balancing, shared user root, dynamic reload or generation reuse.

### Frame and stack contract

At each supported IRQ vector (EL1h and AArch64 EL0t), save before calling Rust. Every 16-byte-aligned 832-byte run frame contains X0–X30, SP_EL0, ELR_EL1, SPSR_EL1 including NZCV and DAIF, all 32 full Q registers, FPCR, FPSR, TPIDR_EL0 and TPIDRRO_EL0, a snapshot of TPIDR_EL1 for verification, and initialized padding. Preserve SP_EL1 by the exact stack adjustment and restore the prior SP before ERET. No task can install a privileged thread pointer or unverified EL/mask bits. Clear the kernel FP controls after saving. Preserve the original state on a returning IRQ. Pin every field, size and alignment independently of assembly per [ADR-0046](0046-compile-time-assembly-layout-checks.md). Cortex-A72 has no SVE or SME state. Unsupported exception classes and ELs take a masked terminal path.

Construct fresh user frames from initialized kernel storage with an admitted executable entry, valid user SP and EL0t with D/A/F masked and I clear. Never inherit another task's registers. The preemptive SVC entry can use the full run frame with the same synchronous ABI and FP state contract. Preserve the existing 272-byte GPR plus 528-byte FP spill and its linked checks on the cooperative path. Validate synchronous origin, EC and caller before dispatch. Never return privileged values supplied by EL0 as control state.

On the run path EL1 permits interrupts only in the dedicated register fixture and the guard-free idle boundary. SVC, IRQ, root transitions, user copy, queue transactions and selection run with DAIF masked. No asynchronous nesting or suspended kernel call frames. Return to the interrupted EL1 context on an idle IRQ, then select at the masked safe point. A masked SVC completing while a tick becomes pending leaves it deliverable on return. Do not discard an overdue tick by gratuitous rearming. Keep exception stacks per CPU. Bound the largest reachable compiled chain per supported entry including its assembly spill and any interrupted stack already live. The cooperative retained SVC, full SVC and IRQ are mutually exclusive under these masks. Check high-water or canaries at runtime and emitted stack use separately. Reserve a terminal path that cannot recursively consume the failing stack.

### Timer, interrupt completion and sleep

Before allowing the first run exception on each CPU, program CNTKCTL_EL1 to zero. When the PMU is present, clear and verify PMUSERENR_EL0 to deny EL0 performance monitor access. Reject unsupported PMU discovery values. Clear SCTLR_EL1.UMA while preserving other control bits. Synchronize and read back that EL0 cannot write DAIF or program either timer, read either counter, or use the counter event stream. Verify this configuration for every participating CPU. Never delegate timer control to EL0. Use disposable EL0 negative images to verify privilege traps for attempted DAIF and timer writes. An unexpected return or a different fault fails qualification.

Use CNTVCT_EL0, CNTFRQ_EL0 and the local virtual timer, PPI 27. Validate frequency and nonzero bounded interval. Use a nominal 5 ms slice, rounded up to a counter tick. Each CPU programs only its bank, with the distributor initialized once and GIC priority masks admitting wake sources. Disable or mask the source during setup, set a future compare, synchronize and arm before exception return. No deadline is inferred from host elapsed time.

In the HAL `enable` and `disable` keep taking `IrqNumber`. Change `acknowledge` to return `Option<IrqAck>` and `end_of_interrupt` to consume `IrqAck`. Give the must-use, non-Copy, non-Send token a decoded line and an opaque controller value. Only the acknowledging CPU and controller may complete it. No Drop-side MMIO. Update the shared fake and test full-value pairing separately from line selection.

Use the combined priority-drop and deactivation mode (EOImode zero) on every interface. Read GICC_IAR once. Retain the full acknowledgement value until the matching EOIR write, separating INTID from the source bits. Treat 1020–1023 as special, with no EOI or tick. A spurious return provides no synchronization for shared data. Use explicit acquire/release ordering for work. For an actual timer interrupt mask the level source and synchronize before EOI. After EOI, rearm with a fresh future deadline for another slice. Only a completed isolated T-081 fixture or a terminally stopped CPU may leave the source quiescent in C3. Order device writes and complete deactivation before returning. End a real unexpected interrupt once before stopping. No shared lock, heap, formatted output, unbounded retry or context transfer in the acknowledgement interval. Qualify this on real hardware only in Phase D.

Idle stays outside the FIFO per [ADR-0026](0026-idle-dispatch-fallback.md). Keep I masked while acquiring a fresh pending-work and stop snapshot immediately before DSB and WFI. A pending enabled interrupt can wake WFI even with I masked. After wake enable IRQ delivery only at the guard-free boundary, synchronize, remask and recheck. Spurious returns are allowed. Test publication before sleep, between check and sleep, and during sleep. T-082 retains a recurring stop-poll PPI on every admitted CPU, even after the last user exits. A store or SEV alone cannot be relied on to wake WFI. Exercise a stop published after the final check with a real sleeping CPU and a timer-disabled negative control. T-083 must separately prove SGI wake with the timer off.

### Selection, IPC and stop

A bounded owner-local ready set contains exactly the runnable registrations assigned to this CPU. Rotate once per eligible timer interrupt or explicit yield, choosing the next ready slot cyclically and skipping blocked and retired registrations. The running slot cannot appear twice. With K fixed local slots, a continuously runnable task receives a turn within K eligible selections even when other tasks intermittently wake. Advance the cursor from the last selected slot, including after exit. An EL1 critical section can delay delivery. No absolute scheduling deadline follows from emulator timings.

At an EL0 interrupt or syscall boundary, finish the exception-specific operation, then copy the complete outgoing frame to its retained slot if resumable. Select and validate the next registration under masks. Install the selected regime, copy the chosen frame into the return area, drop all references and only then restore and ERET. A yielding SVC stores its completed result before suspension. Exit invalidates run eligibility permanently and leaves no pending waiter. Empty selection returns to the initialized EL1 idle context with an empty low root. Keep the v1 IPC commit atomic with local interrupt exclusion. A failed send preserves the sender's capability and both tables. Bind a pending wait to an exact owner, Task generation and endpoint. A cancellation checks that identity before changing anything. Preserve v1 nonblocking EL0 `Pending`, `Delivered` and retry semantics. Only an explicit task yield requests a returning scheduling suspension. A timer can rotate any resumable task. Do not grant the new CPU-bound tasks endpoint authority before the C4 protocol. Test the IPC rules against the actual kernel primitives under host interleavings. The cooperative demo retains its private paired endpoints.

For pending receivers use a protected per-endpoint binding carrying the Task and endpoint generations and owner. Require a matching identity for repeat receive, completion and cancellation. No second receiver may consume a reserved delivery. In this phase assign one nontransferable receive right per endpoint and exclude delegation of that right at grant time. Exclusive exit checks every assigned endpoint before retirement. Cancel only that owner's `RecvWaiting` registrations. A completed delivery can own a transferred capability. On terminal receiver exit, seal the endpoint and quarantine the queued delivery and any capability with the retained registration, without returning ownership to the sender or admitting another receiver. The terminal transition logically destroys the receive endpoint even when previously empty. Retain its slot without reuse. Check the endpoint cap for resolution, kind and rights, then validate any transfer handle and TRANSFER right. A sealed endpoint fails the subsequent live-object check with `StaleHandle`, before queue capacity or capability extraction. This preserves [ADR-0030](0030-syscall-abi.md) precedence. Preserve `QueueFull` on a matching repeated receive before delivery. Both sender-first `SendPending` and receiver-first `RecvComplete` retain undrained payload and capability under quarantine. Wrong receivers cannot bypass the identity check through an equivalent cap. Cover multiple pending endpoints, failed transfer, wrong-owner collection and cancellation, full receiver table and retry, and exit with an undrained delivery. Preserve the existing ABI status encoding and runnable state for Pending. No shared mutable endpoint before C4.

Before admitting concurrent tasks, arm a monotone stop request and per-owner stopped acknowledgements. Any panic, non-SVC fault or violated invariant first masks DAIF and release-publishes stop without acquiring application locks. The faulting owner abandons its exception path without unwinding or freeing anything. It may release-publish its own terminal acknowledgement only after it can make no further application access. Other owners acquire the request. Each CPU writes only its own acknowledgement word. The observer acquires every word before reporting a complete stop. A terminal acknowledgement forbids all subsequent application access, including through an interrupted stack. T-082 admits only private mutable application data and immutable shared inputs. Other CPUs observe stop at timer, syscall, selection and idle safe points. They finish or abandon private work, release outstanding shared access, publish their own terminal bit and park masked without further application access. No CPU may claim global quiescence until all admitted CPUs acknowledge. Missing acknowledgement is bounded failure, never permission to resume or reclaim. A failure inside a critical section may strand ownership forever. Do not unwind, recover that state, or block on its lock. Use fixed per-core diagnostics and bounded external observation. C4 adds direct stop notification before shared IPC and must handle a stranded owner without relying on its lock.

### Exposure and verification

Discharge [T-067](../analysis/tasks/phase-b2/T-067-adversarial-el0-smoke-image.md) with real private EL0 calls before extending ordinary authority, buffer use or image trust. In T-082 repeat the ADR-0034 assessment against the actual loaded images, privileged write paths and transition surface before enabling preemption. Keep W+X privileged mappings for this fixed trusted QEMU workload only. No writable kernel mapping reaches EL0. Reassess the reserved ADR-0034 before accepting a kernel write primitive, new loader trust boundary or deployment beyond this board. User faults stop the machine. They do not imply process isolation or supervision.

Use distinct GPR, vector, FP control, thread-ID and privilege sentinels, repeated interrupted progress and post-return checks. Show actual IRQ source, acknowledgement, rearm, EOI, masks, high vectors, stacks and TTBR0/1 under the user root. A subsequent counter sample or marker alone cannot prove interrupt entry. Require bounded QEMU evidence with exact ELF hashes and fault rejection on 1/2/4 CPUs for debug and release, console on and off. Demonstrate non-yielding alternation and overlapping progress via independently observed per-core counters. Retain the separate one-core, EL2, perf, malformed guest and stop controls.

### Simulation

| Transition | Ordered action | Required observation |
|---|---|---|
| 1. First entry | Admit banks, release setup, collect Ready and commit at the final failure acquire | Abort before cutoff, stop after cutoff, no early dispatch and correct owner, EL and masks |
| 2. PPI at EL0 or safe EL1 | Save all, acknowledge, silence, complete, rearm and restore | Distinct sentinels survive, no spurious EOI or storm |
| 3. Tick with two runnable users | Preserve A, select B, validate B and switch root, ERET | Repeated A/B rotation without yield, peer progress |
| 4. Syscall suspension or exit | Commit once, drop borrows, save result or retire and select | Correct return identity, no duplicate delivery or stale wake |
| 5. Last exit, work or stop races sleep | Install empty root, masked recheck, WFI, deliver, recheck | No lost wake, all stop acknowledgements precede quiescence |

### Dependency chain

1. [T-080](../analysis/tasks/phase-c/T-080-establish-per-core-task-ownership.md) supplies ownership, retained lifetime and the local root transition.
2. [T-081](../analysis/tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) implements rows 1–2 and the complete interrupt control before dispatch changes.
3. [T-082](../analysis/tasks/phase-c/T-082-enable-preemptive-scheduling.md) proves rows 1–5 under preemption and discharges T-067.
4. [T-083](../analysis/tasks/phase-c/T-083-implement-cross-core-ipc.md) introduces shared IPC and stop IPIs. [T-084](../analysis/tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) owns live mapping changes and reclamation.

## Consequences

### Positive

A full return frame avoids suspending a Rust borrow in preemptive code. Stable affinity gives each future wake a single destination.

### Negative

Extra state costs memory and save time. A pinned queue can leave a CPU idle while another has work. Stopped CPUs cannot recover or release retained resources.

### Neutral

The compatibility image remains independently testable. Neither board-level timing nor host-model interleavings substitute for hardware validation.

## Pros and cons of the options

### Option 1

- Pro — Local selection never waits for a remote scheduler.
- Con — A CPU cannot borrow work from its neighbor.

### Option 2

- Pro — Global placement can balance uneven load.
- Con — Arbitrary interrupted kernel borrows and migratory lock ownership need a broader design than C3 permits.

### Option 3

- Pro — The cooperative return path can stay unchanged.
- Con — A CPU-bound user can starve every other local task.

## References

- [Earlier controller contract](0011-irq-controller-trait.md)
- [Cooperative entry and its preemption forecast](0037-el0-entry-context.md)

- [Arm PMUSERENR_EL0](https://support.arm.com/documentation/ddi0601/2021-06/AArch64-Registers/PMUSERENR-EL0--Performance-Monitors-User-Enable-Register) controls access to performance monitors.
- [Arm CNTKCTL_EL1](https://support.arm.com/documentation/ddi0601/2020-12/AArch64-Registers/CNTKCTL-EL1--Counter-timer-Kernel-Control-register) and [SCTLR_EL1.UMA](https://support.arm.com/documentation/ddi0601/2026-03/AArch64-Registers/SCTLR-EL1--System-Control-Register--EL1-) define the EL0 access gates.
- [Arm Generic Timer guide, section 3](https://documentation-service.arm.com/static/633d612a4c59b30b51771183#page=13) describes the level source and deassertion before GIC deactivation.
- [Arm GICv2 specification, IHI 0048B.b](https://documentation-service.arm.com/static/5f8ff196f86e16515cdbf969?token=#page=38) covers special IDs, acknowledgement and completion.
- [Arm interrupt masking and WFI](https://documentation-service.arm.com/static/5ed6547eca06a95ce53f9321#page=7) distinguishes PSTATE masking from controller priority filtering.
- [Local review and dependency rules](0049-phase-c-reviewed-delivery.md)
