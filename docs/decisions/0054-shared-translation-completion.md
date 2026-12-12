# 0054 — Shared translation completion and backing lifetime

- **Status:** Proposed
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C technical decision delegated to Codex)

## Context

This files [ADR-C5-tlb-shootdown](../roadmap/phases/phase-c.md#adr-c5-tlb-shootdown). [C2](0051-pinned-core-state.md) seals mapping edits and retains registered tasks. [C3](0052-pinned-preemption.md) admits complete contexts and [C4](0053-cross-core-ipc.md) provides a terminal failure path. A core with an installed root may cache a translation even after a peer removes its descriptor. A copy through the permanent direct map may still hold the old physical address after every TLB has been invalidated.

The [frame contract](0047-frame-provider-ownership-contract.md) requires exclusive ownership before reuse. The [flush token](0009-mmu-trait.md#revision-notes) identifies its live root but carries no proof of remote quiescence. The [user-copy contract](0038-mmu-translate-and-user-access.md) requires lifetime through the final access.

## Decision drivers

- Close admission without sampling a changing active set. Drain all software users independently of hardware maintenance.
- Exercise real same-ASID replacement, changes to user permissions, translation failure and physical reuse on the existing board.
- Keep the costs of live edits out of ordinary switches and maintain the private loader and published task invariants.

## Considered options

1. A fixed membership rendezvous around edits, with inner-shareable hardware invalidation and explicit completion acknowledgements.
2. Track per-root active CPUs and pin counts, send targeted invalidation IPIs and synchronize generation changes with entry.
3. Retire the full old tree on each change, switch every user to a distinct tree and reclaim old generations after a grace period.

## Decision outcome

Choose option 1 for a bounded domain with one writer on QEMU virt. Use all one to four C1-admitted cores as the possible users throughout its life, including a CPU that is leaving or has yet to install this root. No dynamic membership, ASID allocation, migration, hotplug, user mapper, demand paging or table sharing between distinct roots. Keep ASID 0, CnP clear, one EL1 translation regime and the existing coherent inner-shareable attributes. Keep hardware AF and dirty updates disabled. Do not use SGI 4.

The opt-in `memory-check` run includes the complete remote IPC workload. Between acquiring Execute on each private run stack and starting any user program, all admitted cores execute the shared memory protocol at masked EL1. Each can enter the same live low root. Use ordinary non-global, non-executable, cacheable user data leaves in isolated PMM-owned trees. Probe actual user permissions from EL1. No path can resume a user or service an IRQ during a transaction. Return every CPU to the permanent empty root before application activation. All other supported images keep their existing behavior.

Supersede [ADR-0051](0051-pinned-core-state.md) only for entrance, mutation and reuse inside this isolated domain. Preserve its existing SGIR amendment. Keep task grants, registered roots, frames, stacks and scheduler slots sealed and retained. Extend the local minimum in ADR-0009 for this domain only. Every supported caller continues to obtain at least the local completion the trait promises.

### Membership and access lifetime

CPU 0 owns the private capability table, address-space arena, provider inventory, edit authority and sequence. No shared mutable Rust reference to this state. Publish only atomic commands, registration data and separate one-writer reports. Fix a nonzero ordered epoch for each operation. Refuse wrap, skipped phases and stale reports. New commands follow acquire of every required report for the preceding command. A request to close admission may overlap the outstanding access command. It cannot replace that command or its reports.

1. Publish an access generation and the registration identifying the live root before a release request. Each owner acquires that command. Cache no software root or frame authority across generations. At task entry validate the registration, affinity, open generation and actual TTBR0. A caller with an old ticket must recheck admission before installing a root. Use the [empty-root interval](0051-pinned-core-state.md) on every different-root activation. An old ticket alone can never grant access after reopening at the same PA.
2. The writer closes entry. A caller racing the close may already have passed the last check. Include it in the fixed set regardless. An admitted access retains its entire lease until its owner reports quiescence. Cover hardware loads, read-only table walks, probes, both passes of [copy_from_user](../../kernel/src/syscall/user_access.rs), direct-map access and any activation in progress. Require initialized ordinary backing with no incompatible writer or Rust borrow throughout. No nested application lock, allocation, printing, scheduler switch or suspension of the operation. A denied entrant must report from a safe state too.
3. A participant finishes all old accesses, drops views and references, executes DSB ISH and release-publishes its own exact report. It may then poll high memory only. No further low access, table walk, direct-map dereference of the affected allocation or root installation until a new authorized command. A physical TTBR0 may stay installed across a **leaf** break. This preserves the actual old translation for the hardware test. No software user can refill it after close, but hardware speculation remains possible and is covered by the break and invalidation.
4. CPU 0 also drains its own use. Only closed admission and acquire of the entire matching set authorize the writer. Never infer quiescence from another CPU's idle word, its absence in a sample, or a timer. All command waits use the C3 iteration and counter limits with sticky stop checks including the cutoff. Acquire no lock needed by a participant. PMM transactions are separate nonblocking calls, never held across peer waits. No concurrency with the IPC domain.

### Edits and hardware completion

Use the common [QEMU walker](../../bsp-qemu-virt/src/mmu.rs). A fresh ordinary driver, a copied handle or the primary affinity alone cannot bypass the seal. An internal writer must validate closed ownership, current generation, registered root, page and authorized backing. Restrict edits to preallocated paths or a detached fresh tree. Prevent aliases to a table, bootstrap memory, retained task or another allocation. Only aligned 64-bit descriptor stores. Do not make any executable mapping changes. Instruction cache maintenance for such changes remains outside this contract.

For any valid-to-valid change, including a permission change, first remove the leaf. Complete the break before installing the replacement. After an invalidating store, use compiler-visible DSB ISH, TLBI VMALLE1IS, DSB ISH and ISB on the writer. Use VMALLE1 for the single-member case. This covers all EL1&0 stage-one translations for the current VMID in the domain, including cached walk state. It over-invalidates by design. Use the same conservative maintenance after publishing a new valid descriptor. Suppressing memory effects in inline assembly is forbidden. Issue no local or broadcast maintenance for an unchanged leaf on a rejected operation. Switching an unrelated local root still uses local VMALLE1 with the empty root installed.

The last DSB completes the hardware maintenance. It does not synchronize another owner's instruction stream or release a software reference. After the hardware sequence the writer release-publishes a fresh synchronization command. Each participant acquires it, performs its own context synchronization before any new access, then release-acknowledges that exact command. Acquire all acknowledgements before reporting external completion, allowing a subsequent make, reopening access or reusing backing. A break may be observed as unmapped only in a separately authorized read interval before make. A compound remap closes users for the complete externally atomic change. Its public completion point is the final acquired set after make. No user can observe the invalid interval of such a compound operation.

### Flush consumers and reclamation

- The [capability wrappers](../../kernel/src/mm/address_space.rs) resolve the exact AS generation and retain their live target through mutation and token discharge. In the shared domain the internal driver's single-address and full invalidation operations both cover the complete hardware scope above. Keep root binding and the still-pending error on mismatch. The committed mismatch and rootless fallback uses the same driver for full invalidation. It cannot turn a committed operation into a failed offer.
- A batch may ignore live tokens only under exclusive closed admission with a full invalidation before any dependent operation. No token, ignored obligation, handle or pending result survives destruction. An internal cap_unmap return identifies quarantined storage until the final software synchronization. It conveys no permission to free. A failed partial transaction strands all affected storage unless a complete rollback can discharge the same obligations.
- The [loader](../../kernel/src/obj/task_loader.rs) remains limited to unpublished boot roots before the seal. The [range fixture](../../bsp-qemu-virt/src/mmu_range_test.rs) runs before admission. Local invalidation suffices for those single-owner mutations including ignored batches and rollback. No other CPU could reach the affected backing. Preserve intermediate ownership and existing terminal quarantine of any unrecovered partial load. Never treat a copied numeric frame as a grant.
- Track every frame of each isolated tree from allocation. Before root destruction close access, remove every leaf, complete invalidations, then command every owner to install and verify the permanent empty root with local invalidation. Require individual reports after those switches. Perform a final full domain sweep and synchronization with no root reachable. Remove the isolated capabilities and arena identity before releasing the tree. No intermediate subtree or old root may be used again as that allocation. The permanent high alias stays mapped but grants no access. Only the exclusive inventory owner can return a discharged frame to the PMM. Verify zeroed reallocation and a new generation even when the PA repeats.
- A missing participant or mismatch blocks advancement and reuse. Publish sticky failure, use the [C4 stop path](0053-cross-core-ipc.md) and never resume, recover locks, free pending allocations or accept a late report. No timer is required for this path. The external deadline covers a stopped CPU, a stuck hardware instruction or a missing terminal acknowledgement. Nothing in this decision proves a hardware latency bound.

### Simulation

| Pre-state | Action | Post-state and required observation |
|---|---|---|
| 1. Epoch open, owner copying | Close after a real translation during the copy | No edit before the last old byte and report, all old bytes match |
| 2. Entrant holds an old ticket, another owner leaves | Close, race the final eligibility check, detach and reopen | Both counted, denied stale entry, no stale root after reuse |
| 3. Cache populated on all CPUs | Break, synchronize, change backing and reduce rights | Same VA yields new data, user write probe denied, independent root still distinct |
| 4. Committed edits, delayed or absent acknowledgement | Discharge matching, batched and fallback obligations | No early release or fake success, timeout stops with storage quarantined |
| 5. Tree retired, fresh physical allocation | Reissue isolated leaf and root, test old authority | Zeroed before use, fresh identity, correct new data, old capability rejected |

### Dependency chain

1. [T-080](../analysis/tasks/phase-c/T-080-establish-per-core-task-ownership.md) supplies the sealed base, ownership and activation order.
2. [T-081](../analysis/tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) and [T-082](../analysis/tasks/phase-c/T-082-enable-preemptive-scheduling.md) establish the admission, complete stack and execution boundary.
3. [T-083](../analysis/tasks/phase-c/T-083-implement-cross-core-ipc.md) provides bounded stop and the independent application workload.
4. [T-084](../analysis/tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) implements all five rows. [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md) verifies their composition.

### Verification boundary

Require host and Miri schedules for both entry orderings, delayed reports, old generations, mismatched and ignored tokens, failed rollback and ownership. Use real 1/2/4-core guests in debug and release with both console settings. On SMP retain a live shared translation across a change, observe actual low loads, AT S1E0R and S1E0W with ordered PAR_EL1 reads, and compare with software walks. Exercise a real in-flight copy and a racing installation. Require separate proof of leaf and root return through PMM. Use private negatives for missing completion, incorrect backing and stale permissions with defined mappings and live storage. Require ordered witnesses of a delayed completion before and after release. Verify emitted barriers, maintenance and activation sites, matched ELF text, call-chain budgets, no unexpected traps, terminal causes and elapsed observer bounds. Do not infer any of these from the acknowledgement count alone.

## Consequences

### Positive

Membership cannot omit a late entrant. High-only quiescence covers both table and direct-map users. Only the shared writer pays for domain maintenance. The domain has no dependency on application lock progress.

### Negative

One slow participant stalls every live edit and can terminate this fixed system. Full invalidation evicts unrelated translations. Tracking the complete frame inventory, holding spare pages and synchronizing each step cost memory and time. The arrangement cannot provide arbitrary concurrent user service or unattended hotplug.

### Neutral

This decision supplies a bounded QEMU implementation with a real hardware maintenance instruction. Coherence, topology, interrupt and barrier behavior on a physical board remain Phase D verification items.

## Pros and cons of the options

### Option 1

- Pro. Fixed-size reports and exact command generations permit a complete membership audit.
- Con. Every admitted CPU must reach a known polling point.

### Option 2

- Pro. Targeted invalidation and asynchronous pin release can scale to unrelated active address spaces.
- Con. Capture of the active set must serialize with entry, exit, mask changes, lost IPIs and pin cancellation. The current board has at most four participants.

### Option 3

- Pro. The old immutable tree remains available during construction of its replacement.
- Con. Doubles peak table storage and still needs proof that old translations and physical accesses have drained before recycling ASID 0.

## References

- [Arm AArch64 memory management guide, chapter 8, TLB scope and break-before-make](https://documentation-service.arm.com/static/68e680a2587fd957f5efd742?token=#page=30).
- [Arm Cortex-A72 TRM, AArch64 TLB maintenance operations](https://documentation-service.arm.com/static/60368ce38f952d2e4134dc2e?token=#page=80).
- [Arm AArch64 memory management guide, chapter 9, AT queries](https://documentation-service.arm.com/static/68e680a2587fd957f5efd742?token=#page=35).
- [Existing translation and reclamation rules](../architecture/memory-management.md).
