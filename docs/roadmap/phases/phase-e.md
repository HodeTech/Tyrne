# Phase E — Driver model and essential services

**Exit bar.** Compose userspace drivers, logging, supervision, block storage, a filesystem and networking. Demonstrate them on QEMU and the declared Pi configuration. A documented template must let another author build and test a driver. Wireless, cloud services and end-user applications are outside this phase.

[ADR-0058](../../decisions/0058-hardware-and-service-milestones.md) separates **E0–E3 on QEMU** from **device integration after D8**. The [execution guide](../execution.md) covers the normal D1 review and the recorded exception for a blocked D1. No task here is active.

**Across E0–E6**, apply the [C exposure gates](phase-c.md#execution-order-and-exposure-gates) at the first relevant change. Before broader image trust, user buffers or authority, repeat [T-067](../../analysis/tasks/phase-b2/T-067-adversarial-el0-smoke-image.md) evidence with the real EL0 image and BSP. Reassess revocation and privileged aliases. Apply the [ADR-0023 triggers](../../decisions/0023-cross-table-capability-revocation-policy.md#why-deferred-the-conditions-for-reopening) before relying on revocation across task tables. Apply the lifecycle table below even when the change occurs before E3.

## Milestone E0 — Fixed userspace services

[T-090](../../analysis/tasks/phase-e/T-090-decide-fixed-services.md) owns the [bootstrap contract](#adr-e0-fixed-services). [T-091](../../analysis/tasks/phase-e/T-091-demonstrate-fixed-services.md) demonstrates it after Acceptance. Use separately built, trusted EL0 images on `virt`, a fixed manifest and explicit grants. Record who creates each endpoint, who starts each image and what can be observed before readiness. Keep the ordinary hello demo available.

**Pass.** A client obtains a real reply from an isolated service. Exercise early request, unavailable service, denied access and exhausted capacity with defined outcomes and no leaked authority. Show bounded completion or a declared stop, with real guest observations and release coverage. Report the task, capability, frame and queue budget. A fixed workload grants no dynamic loading or restart rights.

### Size the whole workload early

E0 records two budgets. Measure the small demonstration and estimate the full E workload, including startup, a failed launch and peak restart overlap. Count separate address spaces, tasks, capability slots per table, endpoints, notifications, stacks, frames and queues. Reserve space for bootstrap and recovery. The [worked example](../../analysis/reviews/business-reviews/2026-12-13-device-readiness.md#a-plausible-service-layout-already-consumes-the-illustrative-budget) shows how a plausible composition fills today's address-space arena. Revisit the estimate at E3, E closure and before adding the real F workload. Never silently merge isolation domains to fit.

Trace the userspace operations needed for each role to actual runtime support or a decision owner. E0 needs usable request and reply bindings. By E3, demonstrate how a service waits, wakes on time, times out a missing peer and reports health without busy polling. Decide the interface before its first use. Distinguish elapsed time for local deadlines from the time basis a connected peer may require.

### Operator experience

Start with a finite scripted request and an observable reply. By E3, provide a read-only diagnostic view over a reviewed local channel. The following labels express user needs. They do not reserve syscalls or promise a shell.

| Question | Example command | Usable outcome |
|---|---|---|
| What can I inspect? | `help` | Available commands and units fit a small terminal. Unknown input gives a short hint. |
| Is time advancing? | `uptime` | A monotonic interval with units or an explicit unavailable result. |
| What is running? | `tasks` | Bounded list of permitted labels and states. No raw addresses or capability values. |
| What capacity remains? | `memory` | Named totals, units and an explicit truncation or unavailable indication. |
| Did recovery succeed? | `services` | Ready, starting, stopped or degraded with a bounded restart count. |

Exercise empty, invalid, long and repeated requests. Bound parsing, response length and wait time. Document how to exit or reconnect. Input requires separate authority and a transport decision. The output-only [Console](../../../hal/src/console.rs) cannot receive commands. A host-driven guest channel can precede UART input.

**Board replay.** The E2 and E3 decisions must also identify a feasible Pi test channel, its owner, approval and required grants before E3 can close on QEMU. Implement and verify the channel at the E integration checkpoint after D8. It must work without E4–E6. One option to evaluate is replaying a fixed local request set and observing the responses through a bounded diagnostic sink. That proves the scripted scenario only. A claim of interactive operation requires actual input and reconnection tests. Compare the actual results with the fixture and keep privileged diagnostics out of production defaults.

## Milestone E1 — Userspace driver template

Accept [the driver task structure](#adr-e1-driver-task-structure). Publish a compiling template and `docs/guides/write-a-driver.md`. Specify the service interface, synchronization model, error vocabulary, MMIO extent, IRQ ownership, delivery, acknowledgement and shutdown. Treat capability names as design choices until the corresponding interfaces exist.

Exercise a modeled device in a separate guest task with explicit memory, IRQ and endpoint grants, plus missing and wrong grants. Validate the typed device access path under [ADR-0038](../../decisions/0038-mmu-translate-and-user-access.md). Test timeouts and duplicate notifications. Keep physical device access behind the integration review.

## Milestone E2 — Log service

Accept [the log format](#adr-e2-log-wire-format) under the [logging standard](../../standards/logging-and-observability.md). Deliver the kernel facade and a userspace receiver with explicit sender authority, versioning, size limits, redaction and loss accounting. Route regular kernel and service logs through it after readiness. Render received records to an authorized, bounded console sink. Demonstrate an actual kernel record and a service record at the output. Preserve a bounded independent emergency console for early boot and failure.

Demonstrate ordering within the promised scope, full queue, missing receiver and malformed record handling. Compare completion time and lost records with logging disabled, normal and saturated. Verify that a failed logger cannot stall unrelated services.

## Milestone E3 — Service manager / supervisor

Accept [the supervision strategy](#adr-e3-supervision-strategy). Define init ownership, fault endpoints, ready states, dependency order, retry ceiling and final degraded state. Use a fixed configuration first. Resolve the following gates **before** enabling the applicable feature, even if it is needed earlier than E3.

| Exposure | Required disposition |
|---|---|
| New EL0 operation, buffers or authority | Reassess the [Phase C contract](phase-c.md), caller binding, rights, user copies and mapping policy. Require real guest acceptance and rejection evidence. |
| Destroy, repeated creation or restart | Prove quiescence, waiter and endpoint cleanup, revoke and drain, safe reuse of IDs, generations, tables and backing, and rollback of incomplete starts. Resolve exhaustion at a recoverable boundary. |
| Multiple memory owners or domain restart | [ADR-0057](../../decisions/0057-phase-c-isolated-owner.md) still limits the isolated controller to one claim per boot. Require a new reviewed design before changing that scope. |
| Wider loading, privileged writes or deployment | Reassess the privileged writable executable alias and reserved ADR-0034. Record and satisfy the resulting requirements before exposure. |
| DMA or shared device buffers | Before first use, prove ownership, coherence, cancellation, completion and safe reuse with every observer accounted for. The QEMU no-IOMMU baseline grants no isolation for a new device. |

**Pass.** Start, detect a controlled failure, restart a real guest service, observe a successful client reply and exhaust the restart policy in a separate run. Compare live resources across repeated cycles. Confirm stale clients receive a defined response and unrelated services continue. Demonstrate the operator view, including degraded state. A full reboot cannot count as a service restart.

## Integration on Pi 4

Require [D8](phase-d.md#milestone-d8--qemu-parity-on-pi-4) and reviewed E0–E3. Replay the fixed service exchange, template fixture, visible log delivery and bounded saturation, recovery, exhaustion and read-only view on the board. Validate the E3 channel on hardware and use the same semantic assertions. A missing channel blocks the replay. Record any instrumentation differences. The fixture can remain synthetic here. Resolve differences before E4. Repeat affected D8 controls on the combined source.

## Milestone E4 — Storage driver

Accept [the block interface](#adr-e4-block-device-interface). Qualify a userspace virtual block driver on QEMU and the selected Pi storage controller on dedicated disposable media. Document the controller choice, sector bounds, completion model, cancellation, DMA disposition and capability scope. Keep boot and recovery media protected.

Verify reads and writes through a client across restart, range rejection, short transfers, unavailable media and interrupted requests. Compare the recorded bytes and resource use. A stub cannot qualify the physical path.

## Milestone E5 — Simple filesystem

Accept [the filesystem choice](#adr-e5-filesystem-choice). State the durability and corruption model and whether the first interface is read-only. Limit block authority to the service and issue scoped file access to clients. Show listing, opening and reading known files after remount, plus missing, denied and invalid entries. Verify clean failure on an incomplete image. Any write claim requires its own interrupted-write and recovery evidence. A read-only filesystem cannot satisfy an update design that requires writable files.

## Milestone E6 — Network stack integration

Accept [the stack choice](#adr-e6-network-stack) and review its license, dependencies, memory footprint and maintenance. Deliver a capability-gated service, virtual NIC and an explicitly selected, policy-compliant **wired Pi transport**. Record controller ownership, buffers, recovery and the DMA decision. No library or controller is pre-approved.

Prove loopback and a host TCP handshake on `virt`. In an isolated lab, verify physical link, bidirectional payload integrity, loss, reconnect and bounded resource use with a test peer on the target board. These tests use synthetic data and no home credentials. F3 owns the protected hub trial. If the board transport is unavailable, E6 stays open.

### Phase E closure

**What entering F means.** An operator can power on a Pi 4 and observe a small, continuously running service workload without a development host. This qualifies the platform for disconnected prototype work. The actual sensor, hub, identity, update mechanism and installation are still unqualified.

Use the existing E integration review for the following end-to-end exercise. Run the same scenario on `virt` and the physical board using the matching target builds. Keep the ordinary demo as a separate regression. Use a synthetic source and an isolated peer. The host may run QEMU, observe the board and act as a peer. It cannot start services, drive the sampling schedule or perform recovery for the guest.

1. **Start from power-off.** Boot the combined release image without a debugger, debug console, interactive setup or host-driven progress. Load the declared configuration, start the dependencies and emit a local ready or degraded state within a declared budget. Boot once with no link. Show which work can still proceed.
2. **Do useful work repeatedly.** A userspace client wakes on a schedule, processes numbered synthetic readings, uses E5 configuration, reports health through E2 and sends results through E6. Confirm each stage from outside the measured path. Check that work stops consuming CPU while waiting and that other clients continue during a delayed reply.
3. **Exercise failure on the combined image.** Interrupt the link, delay the peer, saturate logging and restart a supervised service in separate controlled cases. Repeat storage and network operations across recovery. Bound queued work, expire stale requests, account for drops and recover without a device reset where E3 promises service recovery.
4. **Restart the device.** Confirm the expected configuration after a cold restart and the documented response to missing or inconsistent state. E5 may remain read-only. Identify which later state needs a writable store or explicit reprovisioning and who owns it. Never infer durable settings from a successful file read.
5. **Reconcile the budget.** Compare steady state, peak recovery and repeated cycles with the E0 estimate. Record time to first useful result, missed deadlines, memory and slot high-water marks, CPU use at idle and under load, storage use, rejected work and recovery time. Explain every gap. A workload that depends on the attached test driver, exhausts its budget or cannot resume leaves E open.

Require the [result record](../execution.md#record-a-result), applicable reviews and a reproducible operator guide. Reopen the affected milestone if the full composition fails even when its isolated tests pass. Carry the exact image, limits and unresolved device assumptions into [F planning](phase-f.md#execution-order) and [G preparation](phase-g.md#deployment-prerequisites).

## ADR ledger for Phase E

> **Identity workflow (2026-10-13).** Under Accepted [ADR-0043](../../decisions/0043-documentation-corpus-consistency.md), each row below defines one stable milestone-plus-purpose planning identity. Assign the actual four-digit number only when filing via [write-adr](../../../.agents/skills/write-adr/SKILL.md); preserve the purpose identity as a historical alias in that record and link its ledger row to the filed ADR. Historical numeric aliases/notes below are evidence, not current allocations or reservations. Acceptance criteria above require the future filed record to be Accepted; the planning identity itself has no ADR status or implementation authorization.

| Planned identity | Purpose | Milestone | Historical aliases / notes |
|-----|---------|----------------|------|
| <a id="adr-e0-fixed-services"></a>ADR-E0-fixed-services | Fixed userspace service bootstrap and exchange | E0 | Added 2026-12-13. Allocate at filing. |
| <a id="adr-e1-driver-task-structure"></a>ADR-E1-driver-task-structure | Driver task structure | E1 | Historical aliases (superseded 2026-10-13): ADR-0047; renumbered 2026-05-22, was ADR-0037 (cascade from the Phase C/D renumbering, which shifted onto Phase E's old range) |
| <a id="adr-e2-log-wire-format"></a>ADR-E2-log-wire-format | Log wire format | E2 | Historical aliases (superseded 2026-10-13): ADR-0048; renumbered 2026-05-22, was ADR-0038 (cascade) |
| <a id="adr-e3-supervision-strategy"></a>ADR-E3-supervision-strategy | Supervision strategy | E3 | Historical aliases (superseded 2026-10-13): ADR-0049; renumbered 2026-05-22, was ADR-0039 (cascade) |
| <a id="adr-e4-block-device-interface"></a>ADR-E4-block-device-interface | Block-device service interface | E4 | Historical aliases (superseded 2026-10-13): ADR-0050; renumbered 2026-05-22, was ADR-0040 (cascade) |
| <a id="adr-e5-filesystem-choice"></a>ADR-E5-filesystem-choice | Filesystem choice | E5 | Historical aliases (superseded 2026-10-13): ADR-0051; renumbered 2026-05-22, was ADR-0041 (cascade) |
| <a id="adr-e6-network-stack"></a>ADR-E6-network-stack | Network stack choice | E6 | Historical aliases (superseded 2026-10-13): ADR-0052; renumbered 2026-05-22, was ADR-0042 (cascade). ADR-0052 is now uniquely Phase E's E6: the phase-h/phase-i cascade was completed in this same pass (H → 0063–0065, I → 0066–0068) — see the §Downstream-renumbering note below. |

The former tentative-number workflow is superseded by the dated identity workflow above; filed ADR numbers remain stable history per [ADR-0013](../../decisions/0013-roadmap-and-planning.md).

> **Historical snapshot clarification (2026-10-13).** The 2026-05-22 note below is retained verbatim as evidence of that pass. Its tentative allocations, ceilings and live-file counts are historical, superseded by the stable identities above.

> **Downstream-renumbering note (2026-05-22).** The Phase C/D ADR-number collision fix shifted the entire forward ADR chain up by ten slots, and Phase F gained a new milestone (F5 — secure field update, ADR-0057). Phases **C, D, E, F, G, H, and I** were all renumbered/extended in this pass so the full forward chain is collision-free and ascends with phase order: Phase G's ceiling is **ADR-0062** (G5), and the cascade was carried through **H → 0063–0065** and **I → 0066–0068** (which also freed ADR-0057 for the new Phase F5 placeholder). The new overall ceiling is **ADR-0068** (Phase I's I3). All these numbers remain tentative per [ADR-0013](../../decisions/0013-roadmap-and-planning.md); none collides with a live ADR file (highest live is ADR-0035; the supersession ADR-0036 is the only newly-written one).

## Open questions carried into Phase E

- **E0 / E1** decide which message and readiness conventions can be shared, and when synchronous work needs an asynchronous boundary.
- **E2 / E3** choose the local diagnostic channel, observable fields and loss policy. No implicit input authority.
- **E4 / E6** identify usable board controllers and decide buffer ownership before choosing a stack. Record third-party approval and licensing separately.

## Reading the July inventory

Reconcile the historical entries below against the selected source. The first group belongs at the earliest authority change, usually E0 or E1. The second belongs before the first reclaim path, at latest E3. The third informs E0 runtime and E2 observability. Reconcile polish where each interface is introduced. Record dispositions against the [B.2 fixes](../../analysis/tasks/phase-b2/README.md) and [C limitations](../../analysis/reports/2026-12-12-phase-c-checklist.md) before reusing line-level advice.

## Review-derived work items (2026-07-15 full-repository review)

The 2026-07-15 full-repository review surfaced a cluster of capability-enforcement and object-lifecycle gaps in the current `kernel/src/cap`, `kernel/src/mm`, `kernel/src/obj/task_loader`, `kernel/src/ipc`, and `kernel/src/syscall` code. None of these is exploitable today: `grep` confirms `cap_map`, `cap_create_address_space`, and the other affected primitives have **zero syscall wiring** — every live caller is trusted kernel-internal code (`task_loader.rs`, boot sequencing) or test code, and no EL0 task can reach any of them. That is precisely why they belong on the Phase E backlog rather than an incident report: Phase E is where "userspace drivers as first-class tasks" stops being an architectural claim and starts being real syscall-reachable code (`MemoryRegionCap` for MMIO in Milestone E1, block/network device drivers in E4/E6, task-spawning services throughout). **Each item below MUST be closed in the same change that first exposes its path to a syscall or to a less-trusted caller** — not tracked as a follow-up, not merged as "we'll harden it later." Landing the syscall wiring first and the check second is exactly the ambient-authority window CLAUDE.md rule 1 forbids.

### Epic 1 — Capability-ownership enforcement (close before the syscall wires the path)

These gate Milestone E1: a driver's `MemoryRegionCap` for its device's MMIO is backed by the same `cap_map`/`cap_create_address_space`/`cap_derive` machinery audited here, and by extension every later milestone that maps device memory into a task (E4 storage driver, E6 network stack integration).

- 🟠 **HIGH** — `cap_map`/`cap_create_address_space` accept a caller-chosen `PhysFrame` with no memory-ownership capability check — an ambient-authority gap: any caller that reaches these functions can map arbitrary physical memory into an address space regardless of who owns it.
  - **Location:** `kernel/src/mm/address_space.rs:728-746` (`cap_map`); also `kernel/src/cap/mod.rs:85-86` (`CapKind::MemoryRegion` reserved but unimplemented).
  - **Action:** Treat as a hard architectural precondition, not a follow-up. Land the `MemoryRegion` capability / Untyped-style frame-ownership discipline (already tracked against [ADR-0028](../../decisions/0028-address-space-data-structure.md) for B4+) and thread a frame-ownership check through `cap_map` **before** any syscall exposes it to userspace — concretely, before Milestone E1's driver template can hand a real `MemoryRegionCap` to a driver task. Add a CI or review gate (a comment-linked TODO/ADR condition) that blocks a syscall-dispatch-wiring PR for `cap_map` from merging until the ownership check exists.

- 🟠 **HIGH** — `cap_derive` lets the caller mint a capability naming an arbitrary, unrelated kernel object — there is no check that `new_object` relates to `src` at all, and the [ADR-0014](../../decisions/0014-capability-representation.md) src↔object correlation was never implemented.
  - **Location:** `kernel/src/cap/table.rs:258-320` (`cap_derive`; doc at 243-247).
  - **Action:** Split the kind check out from the existing rights validation (which stays unchanged: DERIVE-present, then no-widening). Add the kind check using the accessors that actually exist — there is **no** `rights_and_kind_of` helper: the `entry_of(src)` lookup already inside `cap_derive` resolves the source capability, so compare its kind (`entry.capability.kind()`, i.e. `Capability::kind()` → `self.object.kind()`) against `new_object.kind()` (`CapObject::kind() -> CapKind`), returning `CapError::WrongKind` on mismatch. Minimal, safe, zero-cost. This does not break the one legitimate current call site (`cap_create_address_space` in `kernel/src/mm/address_space.rs:674-678`, which already independently checks `parent_cap.kind() == CapKind::AddressSpace` at line 551 before calling `cap_derive` with a fresh `CapObject::AddressSpace(handle)`; kind always matches there). For the deeper same-kind/different-instance case (e.g. an AddressSpace-DERIVE holder minting a cap to a *different* AddressSpace it was never granted), write a short ADR-0014 revision note (or successor ADR) formalizing that `cap_derive` is a "mint-new-object under creation-authority" primitive, not a same-object narrowing primitive — this was explicitly promised in ADR-0014 and never delivered.

- ⚪ **LOW** — `cap_derive`'s object-identity behavior is completely untested — no test pins whether a kind- or instance-mismatched `new_object` is accepted or rejected.
  - **Location:** `kernel/src/cap/table.rs:1123-1317` (test module).
  - **Action:** Add at least two tests once the kind-check above lands: (1) a positive/negative pin for cross-kind derivation (`cap_derive` from a `Task`-kind source with `new_object = CapObject::Endpoint(...)`); (2) if same-kind-different-instance derivation is intended to stay permitted (the `cap_create_address_space` "mint new" pattern), a test that documents this by name — e.g. `cap_derive_same_kind_different_object_is_permitted_by_design` — so the behavior is pinned rather than accidental.

- 🟡 **MEDIUM** — `link_child`'s (believed-unreachable) `InvalidHandle` path permanently leaks the already-popped free-list slot, with no `debug_assert` unlike the file's other "should never happen" branches.
  - **Location:** `kernel/src/cap/table.rs:613-628` (`link_child`); call sites at 220-227 (`cap_copy`) and 300-306 (`cap_derive`).
  - **Action:** Either (a) push `new_index` back onto the free list before returning the error (mirror `free_slot`'s prepend), or (b) reorder so the parent's liveness is validated *before* `pop_free()` is called — `link_child` could take an already-resolved `&mut SlotEntry` for the parent instead of an `Option<Index>`, eliminating the ordering hazard entirely. Either way, add `debug_assert!(false, "link_child: parent slot is empty")` matching the file's existing convention so a future invariant violation is caught loudly in tests rather than silently shrinking table capacity in production.

- 🟡 **MEDIUM** — W^X is unenforced by the mapping primitives: flags flow unchecked from caller through `cap_map` to `Mmu::map`, and neither `cap_map` nor the encoder rejects WRITE+EXECUTE.
  - **Location:** `kernel/src/mm/address_space.rs:728-746` (`cap_map`); cross-checked against `hal/src/mmu/vmsav8.rs:342-350` (`flags_to_descriptor_bits`).
  - **Action:** Enforce the invariant at the **shared, lower layer** — `Mmu::map` or a new shared `MappingFlags::validate()` — by rejecting `WRITE && EXECUTE && USER` (the userspace W^X case) with `InvalidFlags`, *not* at `cap_map`. Scope the check to the USER-tagged case specifically: kernel-only `WRITE && EXECUTE` — the existing ADR-0034-blessed bootstrap RWX block mapping — stays permitted until the ADR-0034 per-section kernel-image remap lands, so the guard must not reject it. `cap_map` is **not** the universal chokepoint: the task loader and bootstrap map pages by calling the mapper directly, bypassing `cap_map` entirely (this is exactly the direct-caller path the companion finding immediately below covers). Landing the check in the shared validation point closes the gap for every caller by construction. Keep the **same** `WRITE && EXECUTE && USER` rejection at `cap_map` too, framed as **defense-in-depth** at the capability layer — so the capability path still fails closed even if a future refactor moves the lower-level check. Both are independent of, and cheaper than, the broader ADR-0034 per-section kernel-image remap work.

- ⚪ **LOW** — `Mmu::map`/`flags_to_descriptor_bits` do not structurally reject WRITE+EXECUTE+USER — W^X is upheld only by loader-call-site discipline, not by the primitive itself. **This is the primary, shared enforcement point** the finding above defers to (it covers the direct loader/bootstrap callers that bypass `cap_map`); the `cap_map` guard is the defense-in-depth companion, not the authoritative check.
  - **Location:** `bsp-qemu-virt/src/mmu.rs:259-271` (`Mmu::map`'s only flag-combination rejection today is DEVICE+EXECUTE); `hal/src/mmu/vmsav8.rs:319-350` (`flags_to_descriptor_bits`).
  - **Action:** Make the shared MMU validation — `Mmu::map`, or a shared `MappingFlags::validate()` it calls — the **authoritative** rejection point for `WRITE && EXECUTE && USER`, returning `InvalidFlags`: it is the one point every direct mapper caller (`cap_map`, the task loader, bootstrap) passes through, so the userspace-W^X gap closes there by construction. Keep **matching** defense-in-depth checks at the two layers bracketing it — the VMSAv8 descriptor encoder (`flags_to_descriptor_bits`, the last line before the raw descriptor bits; mirror its existing DEVICE+EXECUTE guard) and `cap_map` (the capability layer, per the finding above) — so all direct callers stay covered even if one layer is later refactored. Continue to permit kernel-only `WRITE && EXECUTE` (the ADR-0034-blessed bootstrap RWX) at every layer until the per-section remap lands. Cheap now, before any userspace-reachable map-style syscall exists; expensive to retrofit once multiple callers depend on the permissive behavior.

- ⚪ **LOW** — `resolve_address_space_cap` checks capability kind only, never rights — `CapRights::EMPTY` still grants full map/unmap/activate authority.
  - **Location:** `kernel/src/mm/address_space.rs:430-441` (`resolve_address_space_cap`), used by `cap_map:738` and `cap_unmap:782`.
  - **Action:** Before any syscall wiring exposes `cap_map`/`cap_unmap` to userspace, land the per-operation rights bits (MAP/UNMAP/ACTIVATE) the doc comment already anticipates for "B5+", and have `resolve_address_space_cap` take an expected-rights parameter so `cap_map` and `cap_unmap` can each demand the specific bit they need instead of sharing one kind-only check.

- ⚪ **LOW** — `AddressSpaceCap` authority is kind-only (any AS cap of the right kind grants full map/unmap/activate), not rights-gated per operation, and this gap has no entry in `security-model.md`'s open-questions list (unlike the kernel-image W^X gap, which does).
  - **Location:** `kernel/src/mm/address_space.rs:408-441` (`resolve_address_space_cap` doc + body).
  - **Action:** Add an entry to the security model document's Open Questions recording that `AddressSpaceCap` authority is currently kind-gated rather than rights-gated, and that this must close before `cap_map`/`cap_unmap` become syscall-reachable — at which point a holder of any narrowed/derived AS cap (e.g. one meant only to `activate`) could `unmap` arbitrary pages in that AS. Companion documentation fix to the finding directly above; do not merge one without the other.

- ⚪ **LOW** — Revisit mapping invalidation when activation or ASID assignment changes. [T-040](../../analysis/tasks/phase-b2/T-040-mapperflush-asid-discriminant.md) binds each token to its live root. V1 uses local invalidation with ASID 0 across all roots. Activation sweeps the local TLB when it switches roots under that shared ASID. The [Phase C shootdown decision](phase-c.md#adr-c5-tlb-shootdown) must account for token lifetime, inactive address spaces and completion before frame reuse.


### Epic 2 — Object lifecycle & reclaim

These gate Milestone E3 (service manager/supervisor): crash-and-restart of a supervised task is the first realistic trigger for reclaiming task-owned kernel resources at runtime rather than only at boot. They also connect directly to the existing Phase-C carry-forward **EL0 fault containment (K3-4)** — already tracked in `phase-c.md`'s carry-forward list and targeted at Phase E ("first real driver task") rather than Phase C. K3-4's supervisor-endpoint fault delivery is exactly Milestone E3's "Fault-endpoint plumbing" sub-item; closing K3-4's *fault-reporting* path and closing this epic's *resource-reclamation* path are two halves of the same restart story and should land together — a supervisor that can observe a crashed task's fault but cannot reclaim its address-space arena slot, frames, or capabilities has only solved half the problem Milestone E3 exists to solve.

- 🟡 **MEDIUM** — every failed `load_image` call permanently burns one of only 8 total address-space arena slots — no reclaim path exists.
  - **Location:** `kernel/src/obj/task_loader.rs:468-479` (rollback discipline doc), `:810-823` (`rollback()` doc), `:849-851` (`rollback()`'s cap-drop-only cleanup).
  - **Action:** With only 8 total slots, this is not a distant concern — the moment any code path calls `load_image` more than a handful of times without treating every failure as fatal (spawning several userspace tasks in a loop, or retrying after a transient frame-budget miss), the kernel permanently loses its ability to create new address spaces for its entire remaining uptime. Prioritize landing the forward-flagged `MemoryRegionCap`/per-AS-destroy mechanism (or at minimum a `Pmm`-and-arena-level rollback that also frees the AS arena slot) before `load_image` is called more than once per boot in any production path — which Milestone E3's restart loop will do routinely.

- 🟡 **MEDIUM** — `rollback()` leaks the AS arena slot despite an already-reachable, ADR-free function (`destroy_address_space` + `AddressSpace::root_frame`) that could reclaim it and the L0 root frame today.
  - **Location:** `kernel/src/obj/task_loader.rs:824-852` (`rollback()` body); `kernel/src/mm/address_space.rs:306-313` (`destroy_address_space`), `kernel/src/mm/address_space.rs:123-131` (`AddressSpace::root_frame`).
  - **Action:** Wire `rollback()` to resolve `loaded_as_cap` → `AddressSpaceHandle` (mirroring `task_create_from_image`'s own step-1 lookup), call `destroy_address_space(as_arena, handle)`, and `pmm.free_frame(freed.root_frame(mmu))` on the result before (or after) `cap_drop`. This closes two of the three documented leaks (arena slot + L0 frame) immediately, without waiting on the forward-flagged `MemoryRegionCap`/per-AS-destroy ADR — only the intermediate-table leak genuinely needs that future work. Update the `rollback()`/`load_image` doc comments to stop implying the whole leak set is ADR-blocked.

- ⚪ **LOW** — `reset_if_stale_generation`'s capability-leak guard is a debug-only `debug_assert` with no release-mode enforcement.
  - **Location:** `kernel/src/ipc/mod.rs:254-271` (`reset_if_stale_generation`); cross-ref `kernel/src/obj/endpoint.rs:78-114` (`destroy_endpoint`, C3-001 note).
  - **Action:** Track this as a hard precondition for the Phase B.2+ endpoint-destroy ADR ([ADR-0032](../../decisions/0032-endpoint-rollback-and-cancel-recv.md) already references it, and it is the same destroy/drain primitive Milestone E3's task-restart path will exercise): the destroy/drain primitive must not be mergeable until the cap-bearing-slot case is a release-mode-enforced refusal (typed error) rather than a `debug_assert!` — a silent authority leak in release is exactly the failure mode CLAUDE.md rule 1 rules out. No code change is required in `kernel/src/ipc/mod.rs` itself yet, but the tracking issue must say explicitly "promote `debug_assert!` to a release-enforced check," not just "add a drain step."

### Epic 3 — Userland runtime maturation

Findings that don't sit at a capability-mint chokepoint or an object-destroy path, but harden the syscall/IPC/task-creation surface every Phase E service will exercise routinely once real drivers and services (E1 onward) make live syscalls instead of being test/boot-only callers.

- ⚪ **LOW** — `SyscallError::Ipc(ReceiverTableFull)` discloses a different task's private resource state to the sender, outside ADR-0030's stated security justification.
  - **Location:** `kernel/src/syscall/error.rs:145` (`IpcError::ReceiverTableFull => 6,` inside `ipc_error_code`, composed into the stable status `0x206`).
  - **Action:** Either (a) extend [ADR-0030](../../decisions/0030-syscall-abi.md)'s security argument with an explicit rider covering `ReceiverTableFull`/`QueueFull`, documenting why disclosing a communicating peer's transient resource state to a party that already holds a SEND capability to it is an acceptable, bounded leak, or (b) if the leak isn't worth the diagnostic value, collapse `ReceiverTableFull` into a less specific code (e.g. fold it into `QueueFull` or a generic "transfer could not complete, retry" code) that does not name which side's table caused it. Given this is genuinely low-severity and low-likelihood, (a) — an explicit ADR amendment closing the analysis gap — is the proportionate fix, and should land before Milestone E2's log service and E3's supervisor put IPC error codes in front of routine cross-task traffic.

- ⚪ **LOW** — the `has_current_task` / fail-closed-table pairing is enforced only by caller discipline, not asserted inside `dispatch()`.
  - **Location:** `kernel/src/syscall/dispatch.rs:97-110, 144-161`.
  - **Action:** Add a cheap `debug_assert!` at the top of `dispatch` (or a constructor-time check on `SyscallContext`) asserting that `has_current_task == false` implies the caller table cannot resolve any handle — e.g. expose/require a cheap `CapabilityTable::is_empty()` the test-only assertion can call. Converts an implicit, externally-verified contract into a self-checking one, matching the module's stated "single most security-sensitive control-flow join" bar, before Phase E's services turn this join into a hot path.

- ⚪ **LOW** — `task_create_from_image` trusts a caller-constructed `LoadedImage` with no consistency check against the named address space.
  - **Location:** `kernel/src/obj/task_loader.rs:194-229` (`LoadedImage` field-invariants doc), `:917-936` (`task_create_from_image` step 1).
  - **Action:** Either (a) make `LoadedImage`'s fields private with construction restricted to `load_image`'s success path — removing the public-struct-literal convention now that a real consumer (`task_create_from_image`) exists — or (b) have `task_create_from_image` perform a cheap runtime check (e.g. via the [ADR-0038](../../decisions/0038-mmu-translate-and-user-access.md) `Mmu::translate` read-only walk once it lands) that `entry_va` resolves to an EXECUTE|USER mapping inside the AS named by `as_cap` before minting the Task cap. Permissive construction was safe when `LoadedImage` was purely a descriptor (pre-T-024); it is materially riskier now that it seeds a runnable EL0 execution context — and Milestone E1's driver template will be the first non-boot code constructing these routinely.

- ⚪ **LOW** — `task_create_from_image` mints a live task but leaves the source AS capability's unrestricted map/unmap authority untouched.
  - **Location:** `kernel/src/obj/task_loader.rs:892-903` (v1 cap-rights model doc), `:917-967` (`task_create_from_image` body).
  - **Action:** Not currently exploitable — the cap lives only in the fully-trusted `BOOTSTRAP_AS_TABLE`, unreachable from EL0 — but the gap is structural and belongs to the trust-boundary story this module owns. Document explicitly in `task_create_from_image`'s doc comment what the caller is expected to do with `loaded.as_cap` after minting a task (drop it, or keep only a documented-safe use), and/or forward-flag that per-operation AS rights (MAP/UNMAP, already a named B5+ TODO elsewhere in this file — see the `resolve_address_space_cap` finding in Epic 1) must close this gap before `task_create_from_image` is reachable from anything less than fully-trusted kernel-boot code, which Milestone E1's driver spawning will be.

- ⚪ **LOW** — `task_create_from_image` mints a Task cap from an AS cap with zero rights check — not even DERIVE — unlike `cap_create_address_space`'s explicit DERIVE-gated mint.
  - **Location:** `kernel/src/obj/task_loader.rs:924-936` (step 1, no rights check on the resolved AS cap).
  - **Action:** If the intent is genuinely "any AS cap of the right kind authorizes task creation, mirroring the AS kind-only model" (a defensible v1 choice given the project's own documented kind-only AS baseline), say so explicitly in `task_create_from_image`'s doc comment — the same way `resolve_address_space_cap`'s doc explicitly calls out its own kind-only contract — so a future reader doesn't mistake the omission for an oversight. Otherwise, gate on `CapRights::DERIVE` (or a purpose-built right) to match `cap_create_address_space`'s discipline before this function becomes reachable from anything less trusted than boot code.

### Polish & excellence

- **Polish** — Bake rights/kind correlation into `CapRights` or `Capability::new` as defense-in-depth, complementing the `cap_derive` fix above: catches a nonsensical rights/kind combination at construction time rather than relying on every downstream syscall handler to independently check both kind and the relevant right bit. Zero runtime cost in release builds (`debug_assert`); turns a class of "the two are just conventionally correlated" bugs into compile-adjacent, test-caught ones.

- **Polish** — Surface the destroy-drain / cap-leak forward-reference from `obj::endpoint.rs` inside `ipc/mod.rs`'s own module doc, so a reader auditing `ipc/mod.rs` in isolation doesn't have to cross into `obj/endpoint.rs` to get the full picture of an already well-documented hazard — keeps the two halves co-located for the next auditor, and for whoever lands Milestone E3's fault/restart path.

- **Polish** — Track `ObjError::StillReachable`/`references_object` as unenforced before the first destroy-capable syscall lands. A short pre-flight checklist item — "the first live `task_destroy`/`endpoint_destroy`/`notification_destroy` syscall must wire `references_object` across every live `CapabilityTable`, not just one" — prevents this deferred invariant from being forgotten when Milestone E3's supervisor restart path authors that syscall (related tracking: SEC-T028-01 in `sched/mod.rs:958-964`).

- **Polish** — Surface a per-AS live-mapping/frame-count diagnostic accessor (mirroring `root_frame()`). Would help the eventual B4+/E3 per-AS destroy path verify it has fully drained an AS's mappings before freeing the root, and make future OOM/leak debugging on real hardware substantially easier.

- **Polish** — Reserve VA 0 as an unmapped guard page. High-assurance kernels commonly refuse to map the zero page (Linux's `mmap_min_addr`, OpenBSD's default) as defense-in-depth against a kernel NULL-pointer-dereference bug turning into userspace-controlled arbitrary-address kernel memory access. Low-cost, high-signal hardening to consider once image placement becomes policy-configurable rather than a fixed linker-script constant — worth doing before `copy_from_user`/`copy_to_user` (ADR-0038) starts dereferencing user-supplied pointers in earnest for Phase E's driver/service IPC traffic.

- **Polish** — Enforce or forward-flag task-id uniqueness. Currently harmless (`Task::id()` is used only for diagnostics/tests, not as an addressing key), but worth a one-line doc note or a `debug_assert`-level uniqueness check now, before scheduler diagnostics, IPC addressing, or debugger attach start trusting task ids as unique — all plausible needs once Milestone E3's supervisor is watching multiple live tasks.

- **Polish** — Cross-reference the `WidenedRights`/intermediate-frame-count forward-flags already sitting in the task-loader docstrings back to their originating review item (`docs/analysis/reviews/master-review/2026-05-22-152729/tracks/C4-kernel-task-loader.md`), the same discipline already applied to the unsafe-log cross-references, so a future reader doesn't have to independently rediscover which review round motivated each comment.

- **Polish** — Add a structural WRITE^EXECUTE guard to `Mmu::map`/`flags_to_descriptor_bits` mirroring the existing DEVICE^EXECUTE guard (see the matching Epic 1 finding). Converts today's "W^X holds because the one caller behaves" into "W^X holds because the primitive enforces it" — the difference matters precisely because Phase C and beyond add more mapping call sites (per-region `MemoryRegionCap`, a future mmap-equivalent syscall), and each new caller currently inherits zero protection from the trait layer.

---

Covers all 17 review findings + 8 polish items routed to this phase.
