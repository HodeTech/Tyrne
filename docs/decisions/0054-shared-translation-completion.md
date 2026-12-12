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

CPU 0 owns the private capability table, address-space arena, provider inventory, edit authority and sequence. No shared mutable Rust reference to this state. Publish only atomic commands, registration data and separate one-writer reports. Give each command a nonzero strictly increasing epoch. Tie each access ticket to that epoch and the current allocation generation. The controller is the only publisher and each participant the only writer of its report. Use release stores and matching acquire loads, including for close and failure. Refuse wrap, skipped phases and stale reports. New commands follow acquire of every required report for the preceding command. A request to close admission may overlap the outstanding access command. It cannot replace that command or its reports.

1. Publish an access generation and the registration identifying the live root before a release request. Each owner acquires that command. Cache no software root or frame authority across generations. At entry of the fixed EL1 memory task validate the registration, affinity, open generation and actual TTBR0. Reject a stale generation before any table access. A caller that sampled an open ticket must recheck admission before installing a root. Each participant gets at most one use of the command and cannot reenter after reporting. Use the [empty-root interval](0051-pinned-core-state.md) on every different-root activation. An old ticket alone can never grant access after reopening at the same PA.
2. The writer closes entry. A caller racing the close may already have passed the last check. Include it in the fixed set regardless. An admitted access retains its entire lease until its owner reports quiescence. Cover hardware loads, read-only table walks, probes, both passes of [copy_from_user](../../kernel/src/syscall/user_access.rs), direct-map access and any activation in progress. Require initialized ordinary backing with no incompatible writer or Rust borrow throughout. No shared copy_to_user is authorized. Such a copy would require exclusive backing through both passes and the final direct-map write. The controlled write probe runs alone. No nested application lock, allocation, printing, scheduler switch or suspension of the operation. A denied entrant must report from a safe state too.
3. A participant finishes all old accesses, drops views and references, executes DSB ISH and release-publishes its own exact report. It may then poll high memory only. No further low access, table walk, direct-map dereference of the affected allocation or root installation until a new authorized command. The outgoing TTBR0 may stay installed across a **leaf** break. This permits the old translation to remain cached for the hardware test. An admitted participant can still use that translation until it reports. After the last report only speculative hardware refill is possible. The break and invalidation cover it.
4. CPU 0 also drains its own use. Only closed admission and acquire of the entire matching set authorize the writer. Never infer quiescence from another CPU's idle word, its absence in a sample, or a timer. All command waits use the C3 iteration and counter limits with sticky stop checks including the cutoff. Acquire no lock needed by a participant. PMM transactions are separate nonblocking calls, never held across peer waits. No concurrency with the IPC domain.

### Authority at the actual access boundary

Tag every isolated BSP address-space value with its nonzero allocation generation, including all copies. Reserve zero for ordinary retained or boot-only handles. The trusted constructor alone can associate an isolated root with that tag. Invalid tags, old allocation generations, expired commands and foreign owners fail before dereferencing a descriptor or changing TTBR0. Reusing the same PA never restores a stale tag. The initial PMM allocations have no earlier software handles. Recycled identities stay within the isolated domain until final retirement.

Use a private checked driver for isolated operations. The HAL requires Send and Sync, so a reference to a driver alone can never prove local authority. Check the executing affinity, registered PA, allocation generation, exact command and per-owner lease or exclusive writer state at every access. Never construct a second live lease for the same owner. Invalidate it before reporting. Bind the whole unsafe copy call to the same admitted owner. A closing writer cannot revoke a lease in the middle of an access. No user, scheduler slot or unrelated BSP caller receives an isolated address-space value or permission to reproduce one.

Enforce this distinction inside the common edit and read paths. Reject isolated values on the ordinary activation path, including generic HAL activation and pinned task selection. The dedicated admission gate alone may install an isolated root. Root identity queries on stale values give no permission to walk. Verify rejected reads through a new driver and stale copies after physical reuse. Exercise the same activation guard with a stale value, without installing the retired tree.

### Edits and hardware completion

Use the common [QEMU walker](../../bsp-qemu-virt/src/mmu.rs). A fresh ordinary driver, a copied handle or the primary affinity alone cannot bypass the seal. Only CPU 0 can mint an edit permit. Require closed ownership, the current command, the exact capability and live AS arena identity, the matching allocation generation and registered root, and the permitted page, backing and flags. Check that the returned frame on removal is the one in that inventory. Restrict edits to preallocated paths or a detached fresh tree. Prevent aliases to a table, bootstrap memory, retained task or another allocation. Only aligned 64-bit descriptor stores. Do not make any executable mapping changes. Instruction cache maintenance for such changes remains outside this contract.

For any valid-to-valid change, including a permission change, first remove the leaf. Complete the break before installing the replacement. After an invalidating store, use compiler-visible DSB ISH, TLBI VMALLE1IS, DSB ISH and ISB on the writer. Use VMALLE1 for the single-member case. This covers all EL1&0 stage-one translations for the current VMID in the domain, including cached walk state. It over-invalidates by design. Use the same conservative maintenance after publishing a new valid descriptor. Suppressing memory effects in inline assembly is forbidden. Issue no local or broadcast maintenance for an unchanged leaf on a rejected operation. Switching an unrelated local root still uses local VMALLE1 with the empty root installed.

The last DSB completes the hardware maintenance. It does not synchronize another owner's instruction stream or release a software reference. After the hardware sequence the writer release-publishes a fresh synchronization command. Each participant acquires it, performs its own context synchronization before any new access, then release-acknowledges that exact command. Acquire all acknowledgements and recheck sticky failure before reporting external completion, allowing a subsequent make, reopening access or reusing backing. A break may be observed as unmapped only in a separately authorized read interval before make. A compound remap closes users for the complete externally atomic change. Its public completion point is the final acquired set after make. No user can observe the invalid interval of such a compound operation.

### Flush consumers and reclamation

- The [capability wrappers](../../kernel/src/mm/address_space.rs) resolve the exact AS generation and retain their live target through mutation and token discharge. In the shared domain the internal driver's single-address and full invalidation operations both cover the complete hardware scope above. Keep root binding and the still-pending error on mismatch. Committed mismatch and rootless recovery use the same driver for full invalidation. Recovery preserves the committed operation.
- The shared writer may ignore a batch of live tokens only under exclusive closed admission with a full domain invalidation and the same synchronization reports before any dependent operation. No token, ignored obligation, live handle authority or pending result survives destruction. For shared edits the internal driver's invalidation methods include the complete synchronization round before returning to the capability wrappers. A nonreturning stop is the only failure after commit. A raw result pending batch completion stays private to the writer and cannot reach a caller or the allocator until all reports arrive. Do not hold PMM or any shared guard over these calls. Preallocate all frames before mutation. Writer-private metadata borrows do not prevent a participant from acknowledging. Before publication a rejected operation with no committed leaf may return the unconsumed frame to its owner. Keep any installed intermediate storage with its tree. During live use any failed edit sequence stops permanently and strands its outstanding storage, even after a successful break.
- The [loader](../../kernel/src/obj/task_loader.rs) remains limited to unpublished boot roots before the seal. The [range fixture](../../bsp-qemu-virt/src/mmu_range_test.rs) runs before admission. Local invalidation suffices for those single-owner mutations including ignored batches and rollback. No other CPU could reach the affected backing through an authorized mapping or a lease. Preserve intermediate ownership and existing terminal quarantine of any unrecovered partial load. Never treat a copied numeric frame as a grant.
- Track every frame of each isolated tree from allocation. Before root destruction close access, remove every leaf, complete invalidations, then command every owner to install and verify the permanent empty root with local invalidation. Require individual reports after those switches. Perform a final full domain sweep and synchronization with no root reachable. Keep the isolated nondelegable root capabilities and arena inside one kernel owner. The kernel retirement operation must check the exact live cap and matching AS generation before dropping that cap and removing the object. Keep raw arena removal private. Removal ends the live address space and its exclusive backing lifetime under the HAL constructor contract. Surviving copies are inert numeric identities usable for rejection tests only. They cannot authorize activation, a walk, a copy or reclamation. No intermediate subtree or old root may be used again as that allocation. The permanent high alias stays mapped but grants no access. Only the exclusive inventory owner can return a discharged frame to the PMM. Verify zeroed reallocation and a new generation even when the PA repeats. Use the same arena with generation-changing removal and reject the old cap and AS handle after reissue. The allocator must never reissue an outstanding allocation.
- A missing participant or a protocol identity mismatch blocks advancement and reuse. A mismatched flush token with an intact target and owner is instead recoverable as specified above. Publish sticky failure, use the [C4 stop path](0053-cross-core-ipc.md) and never resume, recover locks, free pending allocations or accept a late report. No timer is required for this path. The external deadline covers a stopped CPU, a stuck hardware instruction or a missing terminal acknowledgement. Nothing in this decision proves a hardware latency bound.

### Retirement and handoff

Check failure after each acquired set and before committing a new operation. All shared-root switches, including detach, require checked preconditions and live readback. A mismatch takes the nonreturning C4 failure path even with one CPU. The original bare park cannot report this failure.

At teardown, every participant stays on the verified empty root under masks after its last report. CPU 0 must finish retirement and any verified reuse work, acquire the final complete set and recheck failure before releasing application startup. Peers acquire that explicit release and recheck sticky stop before starting IPC probes or selecting a task. Keep the final C3 checks before entering userspace or unmasking. Failure always defeats success. No failure observation authorizes recovery or continued use of an old lease.

Order release against failure on **one atomic decision word**. Start at Pending. Only the controller may change Pending to Released using a bounded weak compare-exchange loop with acquire and release semantics. Every new C5 fatal path, including final-wait expiry, panic and exception, publishes Aborted to this same word from the stackless failure tail before the C4 failure store and stop notification. A release store of Aborted is unconditional. Never overwrite Aborted with Released. A peer observing abort stops without claiming the cause. An abort ordered before the successful transition prevents all application entry. An abort ordered after it is a C4 run failure even if some owners already entered. A failed controller transition cannot resume a task. The final observer requires both Released and normal C4 success after all acknowledgements. Exercise both orderings.

Reassess [the security model](../architecture/security-model.md) with the actual privileged descriptor and PMM access sites. The sealed application roots and trusted W+X kernel assumption stay unchanged. No external authority, user-selected address, instruction or data source enters this management path.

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

Hold the real copy after the **second-pass** frame lookup and before its direct-map access. Observe closed admission and an outstanding copy, verify the byte read and final report, and only then permit mutation. Hold a prospective entrant before the final admission check, close the gate, require rejection and still count its report. Repeat with the entrant held **after** its last successful check but before its TTBR write. Close while it is there. Prove the writer still waits for its installation, final access and exact report. Also exercise an admitted user leaving the root as admission closes.

Keep peer TTBR0 unchanged from its priming access through the first decisive post-edit low access. Rule out a peer-local flush, root switch or unrelated broadcast masking the tested invalidation. Check the first observation **after break and before make**. Use paired disposable probes of the same address. A completed break must cause a real level-three translation fault on load. In the comparison probe, leave the writer's broadcast pending after publishing the invalid descriptor and DSB. Attempt a load on the primed peer before any release for reuse. Require the retained old value. This probe uses only owned initialized scratch storage. Stop without making a new mapping, reusing backing or authorizing the workload. An absent cached entry makes the comparison inconclusive and cannot qualify the release.

For a separate same-PA change, prime an exclusive writable translation and reduce both EL0 and EL1 permissions to read-only. Check the user write permission fault via AT and the corresponding real store fault in a disposable run. No other owner reads or writes during that exclusive probe. Require the correct PC, fault address, syndrome class, access direction and fault status, with the initiating CPU and complete terminal set. Software walks or AT results alone cannot demonstrate stale TLB eviction. Record maintenance counts and elapsed counter samples separately from IPC.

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
- [Arm stage-one permissions, including both read-only access levels](https://documentation-service.arm.com/static/63a43e333f28e5456434e18b?token=#page=22).
- [Existing translation and reclamation rules](../architecture/memory-management.md).
