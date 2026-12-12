# Business review 2026-12-12 — Phase C preflight

- **Trigger:** maintainer-initiated.
- **Scope:** Phase C planning, its readiness inventory and the B.2/B/C/D/E handoffs; no phase closure.
- **Period:** Phase B closure and T-074 readiness sweep → 2026-12-12 (Europe/Istanbul).
- **Participants:** Codex, acting as a single reviewer in sequential Chronicler, Plan-diff, Learning, Adjuster and Pathfinder passes. No independent-review or maintainer-approval claim.

The plan needs corrections before implementation. The existing readiness index identifies important hazards, but several historical action recipes conflict with its current dispositions or leave a prerequisite to a later milestone. This review records those findings before applying the documentation corrections. B.2 remains active.

## What landed

- **Commits:** `f8e8abb` records the reviewed T-074/T-076 readiness work; `24b3a74` preserves synchronous SVC FP/SIMD; `619fcff` checks the linked SVC path; `72875ee87adfa262c99b01e46934fdaf5f97c24d` is the published B.2 candidate reviewed initially. During this session, the separate PR-follow-up work committed `82333e60db4f3ca21ca4707476f5db54e735ee3d`. Its changes are not authored or runtime-validated by this review.
- **ADRs:** ADR-0040 keeps C/D behind the whole B.2 gate; ADR-0043 gives planned decisions stable purpose identities; ADR-0045's reviewed-execution exception is limited to B.2. Accepted ADR-0046/0047/0048 add layout, backing/lifetime and synchronous FP/SIMD obligations that C must inherit. All earlier filed ADRs were read in numerical order, including dated corrections and reserved 0034's index entry.
- **Tasks closed:** none by this review. T-074/T-075/T-076 remain In Review. No C task exists at the initial review boundary. [PR #50](https://github.com/HodeTech/Tyrne/pull/50) was observed open and unmerged at published head `72875ee`; that observation is not final-tip hosted evidence.

Read scope: CLAUDE.md, current roadmap, all standards and filed ADRs; Phase C in full; Phase B closure/business and seam-security records; T-074/T-075, the B.2 verification packet and step-11 reviews; the linked boot, HAL, exception, memory, IPC, scheduler, security and loader architecture chapters; relevant D/E handoff sections; source inspection of boot/CPU/GIC/MMU, scheduler, IPC, syscall binding/copy, PMM and test/tool interfaces. This is a planning and interface audit, not a fresh whole-repository code audit. Existing runtime/coverage numbers remain attributed to their original revisions.

## What changed in the plan

Before this review, T-074 added 58 readiness rows, followed by the asynchronous FP/SIMD gate under ADR-0048. C1–C5 still have only high-level acceptance criteria and no task contracts. The 46 July findings and 29 polish suggestions remain in imperative form, even when B.2 already changed their premise. The phase sequence and five milestone identities need no structural change.

The correction package will keep that sequence, preserve historical observations and supply an executable task order. Choices of locking topology, PSCI/HAL API, interrupt preemption, ASID policy and lifecycle remain future Accepted decisions. This review does not accept them by writing a roadmap requirement.

## What we learned

**Initial verdict: Changes requested for planning.** The findings below are defects in the implementation instructions or evidence contracts. They do not assert a new exploit in the masked, single-core B.2 workload. The separate [security pass](../security-reviews/2026-12-12-phase-c-preflight.md) evaluates their security consequences.

### PC-01 — High: C1 prerequisites depend on primitives scheduled for C2/C3

The [C1 ownership gate](../../../roadmap/phases/phase-c.md#milestone-c1--secondary-core-start) requires safe StaticCell/PMM/table access, while the historical remediation points at C2 PerCore and C3 without_interrupts. Without a staged bootstrap ownership contract, the first CPU_ON must either bypass the gate or implement later milestones implicitly. Specify a C1 foundation, primary-only initialization and secondary rendezvous with no scheduler/object use; C2 extends that foundation. Do not hold synchronization guards across the architectural switch. The closure helper's placement must preserve Cpu's object-safe contract in ADR-0008; its spelling is not settled by the roadmap.

### PC-02 — High: atomic bitmap operations do not constitute a PMM algorithm

[The PMM recipe](../../../roadmap/phases/phase-c.md#c-readiness-pmm-cross-core) offers fetch_or/fetch_and as an apparent substitute for serialization. Allocation also scans, claims a free bit, updates hint/counters, zeroes and publishes exclusive backing; free has lifetime and reservation obligations. Atomic RMW without ownership arbitration can still issue an already claimed frame. Require one complete algorithm/proof and concurrent uniqueness/exhaustion/reuse tests under ADR-0047, including coupled capability/AS/loader transactions.

### PC-03 — High: secondary boot lacks a concrete physical-entry and power-state contract

C1's proposed start_core argument does not distinguish a physical entry from the high-linked Rust address. [boot.s](../../../../bsp-qemu-virt/src/boot.s) performs primary stack/BSS setup; a secondary must not replay it. A WFE park is not PSCI OFF and cannot be assumed to become a CPU_ON target. [QEMU's boot implementation](https://qemu.googlesource.com/qemu/+/25fef09ce17ac1ae22638a0b57d97c2bd5cd7d83/hw/arm/boot.c) configures powered-off secondaries when its PSCI conduit is enabled; entry behavior depends on boot configuration. Thus the July statement that increasing -smp necessarily races every core through _start is overbroad. Specify the actual ELF/machine/conduit, physical entry, retained context, per-core stack, translation/FP/vector setup and ready publication. Check complete MPIDR affinity separately from a dense array index and GIC target bit; the old mask sketch omits Aff3 and includes non-affinity fields.

### PC-04 — High: the proposed activation reorder is unproved and conflates two operations

[C's activation recipe](../../../roadmap/phases/phase-c.md#c-readiness-activate-barriers) and [D Epic 2](../../../roadmap/phases/phase-d.md#epic-2--mmu--tlb-hardware-correctness) call flush-before-TTBR-install authoritative. They do not establish how outgoing translations cannot refill between invalidation and root replacement. Root/ASID switching and valid-descriptor break-before-make need separate protocols. The [Arm TLB rules](https://support.arm.com/documentation/ddi0487/md/-Part-D-The-AArch64-System-Level-Architecture/-Chapter-D8-The-AArch64-Virtual-Memory-System-Architecture/-D8-16-Translation-Lookaside-Buffers) permit speculative fills. Withdraw the instruction recipe and require an architecture-cited review, compiler ordering and linked/runtime verification. No source reorder is authorized by this finding. Likewise, hardware broadcast is an option, with scope/completion costs, not a free replacement for a lifetime protocol.

### PC-05 — High: C3 can introduce the user-copy race before C5 resolves it

The index links in-flight backing to C3/C5 but assigns the design to the last milestone. [ADR-0047](../../../decisions/0047-frame-provider-ownership-contract.md#revision-notes) already requires stable mappings/backing throughout raw access. Rechecking the leaf does not pin a frame; local IRQ masking does not stop another core. Before concurrent dispatch, require enforced ownership/immutability or the full synchronization/pinning protocol. Keep live cross-core AS mutation disabled until C5 provides remote completion and reclamation safety. Define completion after invalidation/quiescence; "before the next memory access" cannot specify an already-running peer's arbitrary access.

### PC-06 — High: the IPI plan omits the GICv2 acknowledgement token

[gic.rs acknowledge](../../../../bsp-qemu-virt/src/gic.rs) masks IAR to ten INTID bits; EOI writes only that value. SGI completion also needs the originating CPU information. [Arm GICv2 IHI0048B §4.4.5](https://documentation-service.arm.com/static/5f8ff21df86e16515cdbfafe#page=136) documents the match. A sibling send_ipi method alone leaves this gap. Require token-preserving acknowledgement/EOI and both-direction SGIs, repeated same-ID sources and spurious controls. C1's GIC split must include banked SGI/PPI distributor state, not only GICC; timer state is core-local as well.

### PC-07 — High: first IRQ safety is broader than synchronous SVC or a callee-saved context

[ADR-0048](../../../decisions/0048-svc-fp-state-preservation.md) covers returning SVCs only. The current 192-byte IRQ frame leaves reserved bytes unwritten and does not capture a full asynchronous context. Before the first newly exercised IRQ, cover any interrupted compiler FP/SIMD state. Before preemption, define full GPR/system state, SP_EL0/ELR/SPSR, FP controls, EL0 thread-ID state, DAIF restoration, IRQ entry under task TTBR0 and the stack budget with retained SVC frames. A register restriction must be enforced, not inferred from a float lint. C3 must choose kernel preemption/safe points explicitly and keep borrowers from being reentered.

### PC-08 — High: a caller tuple is not an ownership lease; IPC error replacement can lose authority

The snapshot suggestion reads current once but does not keep its Task generation/table/AS alive across use or exclude concurrent mutation. The IPC suggestion returns QueueFull after cap_take without defining restoration of the moved capability. Require an owned/guarded registration binding and a linearization point covering endpoint, capability and scheduler transitions. Cancellation needs matching waiter identity. Existing EL0 send/recv are bare, nonblocking primitives; they do not install scheduler blocking/wakeup. C4 must explicitly decide that integration and any observable ABI change rather than inheriting the EL1 demo's behavior.

### PC-09 — High: cross-core stop is scheduled after shared concurrent execution

C3 can run preemptive work on multiple cores while the panic IPI is introduced in C4. Local DAIF masking only stops the failing core's interrupts; it does not stop peers accessing damaged shared state. C1 needs a bounded startup-failure/park outcome; C2/C3 must settle and enforce the interim stop/quiescence policy before concurrent mutable use. C4 can supply its IPI mechanism later. A lock-taking panic logger cannot be assumed safe when the same lock triggered the panic.

### PC-10 — Medium: the tests do not yet discriminate readiness from marker success

C1 accepts rendezvous prose, C3 assumes two userspace tasks "from B6" although B6 has one hello binary, and C4 lacks lost-wakeup/cap-transfer negative cases. Existing --smp plumbing and hello completion cannot prove online peers, timer delivery, WFI wake or preemption of a task that never yields. Specify 1/2/4-core scenarios, duplicate/missing-core rejection, CPU-bound EL0 fixtures, state sentinels, source/ELF identity, timeout/rejection controls and applicable debug/release/console variants. Host models and Miri check reusable logic, not a fabricated host implementation of architectural context switching. No new external model checker is implicitly approved.

### PC-11 — High: lifecycle work is named without an exposure rule

The carry-forward promises cleanup but the index leaves it under scheduler topology with no dedicated decision trigger. Exited tasks retain state and contexts can reference arena slots while suspended. Require a lifecycle decision before reuse, repeated loading or reclamation: either enforce retained allocations/no slot reuse for the bounded trusted scenario, or implement terminal state, queue/IPC drain, registration retirement and backing reclamation. Generation rollover remains the accepted finite-window limit until a decision changes all users; do not silently poison one arena and reduce its capacity.

### PC-12 — Medium: historical recipes, baseline and B.2 handoff need explicit current dispositions

The old SVC-frame trim, zero-risk IPC return, generic probe/copy fusion, immediate IOMMU API change and debug_assertions console assumption remain executable-looking instructions. B.2 already provides console bounds, page rechecks, structural binding and source-tag corrections; T-074's `eea7369` baseline predates ADR-0048. Preserve original observations but make the current plan authoritative and link each exception to its owner. The separate [PR-follow-up](../../reports/2026-12-12-pr50-review-follow-up.md) records outstanding T-067 real-EL0 rejection evidence. Its proposed disposition needs actual B.2 closure authorization; this review cannot convert it into completed evidence. Refresh the source-bound baseline after the verified B.2 merge, before C runtime edits.

### PC-13 — Medium: D's parity claim conflicts with C/D overlap

D's exit promises all Phase C features while its scope excludes multicore and C may be unfinished. Pin parity to a declared integrated source and name the hardware verification required before claiming C parity. Preserve the B.2 gate and permitted overlap; neither a QEMU result nor the calendar closes D's hardware obligations.

## Adjustments

The following are the review's initial action list. Documentation execution follows this record's commit; later disposition is appended, preserving the findings above.

- [x] Reconcile C1–C5 sequencing, ownership, exposure gates and measurable acceptance. Trigger: this preflight correction package.
- [x] Open Draft tasks using start-task, with dependency/informs links and Accepted ADR gates; retain all five stable planned identities. Trigger: after recording this review.
- [x] Give each unsafe historical recipe a dated current disposition, and reconcile the D activation/parity instructions. Trigger: the same correction package.
- [x] Link the new plan from current.md and T-074/T-075 without promoting a phase/task or altering B.2 evidence. Trigger: planning verification.
- [x] Check the complete document corpus, task DAG, indexes and stored footprint; reread the cumulative documentation diff. Trigger: before handoff.

## Next

- Active phase: B.2; C remains next and gated.
- Active milestone: B.2 integration/authorized closure; no C milestone opened.
- Active task: none selected for C implementation; the first C design task follows T-075 Done and scope review.
- Next review trigger: this documentation correction package, then C1's filed design before any runtime work; every later exposure has its own milestone gate.


## Correction disposition — 2026-12-12

**Planning verdict after correction: ready for maintainer review and, after B.2 closure, C1 design work.** The initial Changes requested verdict above is retained as the finding record. All thirteen findings now have explicit corrected planning contracts; their future runtime obligations are not claimed complete. The five milestones and purpose identities are unchanged, no numeric ADR is allocated, and no C task leaves Draft.

| Finding | Corrected contract / execution owner |
|---|---|
| PC-01 | C1 bootstrap foundation before CPU_ON, then C2 extension; T-077/T-078/T-080. No guard or conflicting shared borrow crosses a switch. |
| PC-02 | Complete PMM ownership/metadata/zeroing/publication, concurrent uniqueness tests and coupled transactions; T-078/T-080. Atomic-bit-only recipe overridden. |
| PC-03 | Actual QEMU ELF/PSCI physical entry, full affinity/index/target separation, primary-only initialization and bounded ready publication; T-077/T-079. |
| PC-04 | C/D withdraw the unproved activation recipe. Local architecture-cited root/ASID review before concurrent dispatch, separate descriptor BBM and later remote completion; T-080/T-084 and D5. |
| PC-05 | Enforced interim AS/backing restrictions before concurrency; full walker/copy/invalidation/reuse protocol in T-084. T-080/T-082 cannot assume a repeated leaf check pins backing. |
| PC-06 | Banked GIC and per-core timer setup plus full SGI acknowledgement/EOI token lifecycle; T-079/T-081/T-083. |
| PC-07 | IRQ foundation split from preemption, initialized/pinned frames, full selected asynchronous state, thread-ID state, DAIF and compiled stack evidence; T-081/T-082. |
| PC-08 | Stable caller lifetime, authority-preserving IPC transaction, identity-bound wait/cancel and an explicit EL0 scheduling/ABI decision; T-080/T-082/T-083. |
| PC-09 | Bounded startup parking, interim fault-stop/quiescence before concurrent shared mutation, then IPI refinement; T-079/T-080/T-082/T-083. |
| PC-10 | Distinct host/linked/real-guest evidence, non-yielding EL0 fixtures, timeout/rejection controls and count-specific 1/2/4-core expectations; T-079–T-085. |
| PC-11 | Lifecycle decision and enforced retained/no-reuse or complete teardown before its exposure; T-080, verified under preemption and memory reuse in T-082/T-084. |
| PC-12 | Dated overrides for historical recipes, concrete owners for all 59 readiness rows, merged-source baseline refresh in T-077, and T-067 evidence inherited without waiver before expanded user-buffer exposure in T-082. T-074/T-075/current.md remain correctly gated. |
| PC-13 | D8 declares a source-bound parity baseline and hardware follow-up during overlap. If C is complete at D8 review, full C hardware parity remains mandatory; T-085 supplies the handoff. |

Verification of the correction package:

- `python3 tools/check-docs.py`: all eight families pass across 455 Markdown files, with zero findings at the correction check. Final link/fragment counts are recorded by the command output; this report does not freeze incidental counts that its own links change.
- A targeted structural check verifies all nine task contracts are Draft, contain every template field/section and 3–8 acceptance criteria, have unique global IDs, an ordered acyclic dependency chain and bidirectional dependency/Informs links. All are indexed and linked from their milestones.
- The same check compares against the committed initial plan: all 59 readiness item/origin pairs, all 46 historical observation anchors, all 29 polish suggestions and all five ADR purpose identities are retained. Every readiness row has a concrete execution owner.
- Cumulative documentation review additionally corrected a closure-task dependency ambiguity: prior C tasks can complete under their ordinary reviewed gates; T-085's final merge/authorization gate applies to its own integration closure. The 1-core controls are distinguished from 2/4-core concurrent positives, and D cannot select an obsolete baseline to waive completed C scope.
- `git diff --check` and `git diff --cached --check` pass; the staged correction documents pass `python3 tools/check-repo-footprint.py` with zero findings.
- No runtime source, toolchain, dependencies, unsafe operations or existing measured results are changed by this package. Cargo/QEMU/Miri are not rerun for documentation edits. The separate concurrent PR50 follow-up through `679e9d6` remains attributed to that work, not to this review.

The new contracts are mutually referential planning documents, so they are delivered together rather than leaving a committed phase plan with unresolved task links. The final handoff remains T-075 verified/authorized closure → T-077 design/baseline → Accepted C1 decision → reviewed T-078 ownership implementation.
