# Phase D — Raspberry Pi 4 (first real hardware)

**Planning · D1 selected.** [B.2](../../analysis/reports/2026-12-12-pr50-merged-source.md) and [C](../../analysis/reports/2026-12-12-pr51-merged-source.md) closed on 2026-12-12. There is no Pi BSP, supported revision or physical result yet. [Current focus](../current.md) owns task state.

**Exit bar.** Boot `bsp-pi4` on a declared physical Pi 4 and reproduce A6, B6 and the full C1–C5 contract. QEMU `virt` remains the regression target. Keep board policy in the BSP and review any change to a shared HAL contract. Application drivers belong to [E](phase-e.md).

## Execution order

Follow **D1 → D3 → D7 → D2 → D4 → D6 → D5 → D8** under [ADR-0058](../../decisions/0058-hardware-and-service-milestones.md). Numbers preserve existing references. Start with observable reset, add interrupts and time, validate the firmware map before using it for general allocation, then establish parity. The [runbook](../execution.md) covers equipment delays, operator steps, failure triage and evidence.

The first three milestones use only a board-specific, reviewed early memory and device window. If that window cannot be established independently of the tree, stop and bring the necessary read-only validation into the boot decision before access. T-087 owns any required minimum checks before first use. Keep general parsing and reconciliation in D6.

### Applying the BSP procedure

The [BSP procedure](../../../.agents/skills/add-bsp/SKILL.md) describes the complete port. Record an owner and evidence for every item. Check each precondition before its first use.

| Checkpoint | Obligations |
|---|---|
| D1 | Boot decision, crate, build and link checks, reset, all applicable pre-Rust invariants, non-returning entry and safe stop without output |
| D3 and D7 | Bounded console and panic output when available, run helper, equivalent of exception diagnostics for the board, staging and capture instructions |
| D2 and D4 | CPU and interrupt prerequisites, valid vectors and asynchronous state before delivery, then timer-specific checks |
| D6 and D5 | Boot information and mappings, CPU and context-switch implementation before dispatch, linked layout checks, cooperative scheduler and userspace smoke |
| D8 | Repeat the complete procedure on the integrated port, including scheduler markers and all core checks. Record any target-specific differences. |

Apply audit, warning-free builds, review and commit requirements to every increment. Only the complete port can satisfy the full procedure.

## Milestone D1 — `bsp-pi4` scaffolding

1. [T-086](../../analysis/tasks/phase-d/T-086-decide-pi4-boot-flow.md) files [the boot flow decision](#adr-d1-pi4-boot-flow). Record revision and firmware provenance, permitted image composition, entry state, reset ownership, memory and reservations, initial stack and secondary disposition. Separate documentary guarantees from observations owed at D7 and D8.
2. After Acceptance and T-086 completion, [T-087](../../analysis/tasks/phase-d/T-087-scaffold-pi4-bsp.md) builds a separate BSP crate, linker script and reset path ending in a parked placeholder. Supply a matching `config.txt` example.
3. Inspect entry, segments, initial stack, BSS and all reserved extents on a clean `cargo build --target aarch64-unknown-none -p tyrne-bsp-pi4`. Verify applicable [pre-Rust obligations](../../standards/bsp-boot-checklist.md), unsupported entry stops and the ordinary QEMU regression. Record a D1 review. No console or media claim follows from the ELF.

## Milestone D3 — Pi 4 PL011 UART

[T-088](../../analysis/tasks/phase-d/T-088-enable-pi4-serial-output.md) owns the [console decision](#adr-d3-pi4-console) and implementation. PL011 is the candidate. Compare it with mini-UART and verify controller, ownership, pin mux, clock, baud and initialization on the named configuration. Document any change to the candidate.

Require an Accepted decision, a bounded [output-only Console](../../../hal/src/console.rs) implementation, host tests for calculations and busy handling, and linked markers for the build, entry and pre-park stages. Document truncation. Treat modeled output as a diagnostic. D7 owns the physical verdict.

## Milestone D7 — SD-card boot

[T-089](../../analysis/tasks/phase-d/T-089-verify-pi4-cold-boot.md) produces a reproducible staging directory, manifest and `docs/guides/boot-pi4.md`. Follow the [cold-boot procedure](../execution.md#prepare-and-run-d7). Keep externally provisioned prerequisites separate from Tyrne output.

Pass only with repeatable physical serial identification on the declared board, a distinct-build control, rejection of an old or incomplete trace and a successful replay from the guide. Account for silent runs. A firmware splash, model output or single unidentifiable greeting is insufficient. Timer delivery, interactive input and kernel parity remain open.

## Milestone D2 — GIC-400 implementation

Accept [the controller decision](#adr-d2-gic400-register-layout) before implementing `IrqController`. Verify the actual interrupt map, bounds, priorities including private interrupts, routing, CPU interfaces, source identity and full acknowledgement/completion discipline. Reconcile the [QEMU GICv2 scope](../../decisions/0036-qemu-virt-gicv2-no-iommu-v1.md) with board-specific differences.

Before the first newly exercised interrupt, repeat the applicable [C interrupt gates](phase-c.md#execution-order-and-exposure-gates) on the target. Verify vector and frame backing, stack bounds, asynchronous integer and FP/SIMD preservation, mask transitions, core-local controller initialization and the chosen source's readiness. Keep the timer disabled until D4 prerequisites hold. D8 repeats this evidence under load.

Require host layout and limit tests, a board build and observed delivery and completion of a controlled source with installed vectors. Check spurious handling without completing a nonexistent interrupt. Use a dedicated test path. Preserve [cooperative masking](../../decisions/0055-cooperative-interrupt-mask.md).

## Milestone D4 — ARM generic timer on Pi 4

Implement `Timer` using the verified frequency and board interrupt route. Test unit conversion, deadline bounds and disarm behavior. Compare measured intervals with an independent time reference using declared tolerances. Demonstrate repeated delivery, acknowledgement, rearm and quiescence on the boot CPU. Cover per-CPU ownership and preemption at D8. No frequency is inherited from QEMU.

## Milestone D6 — DTB parser (`tyrne-dt`)

Accept [the parsing scope](#adr-d6-dtb-parsing). Establish trusted readable bounds before reading the header, account for reservations and validate cell widths, offsets, sizes and bus translations. Decide ownership and allocation for use before general memory initialization. Avoid an allocator that depends on the result being parsed.

Require a typed, bounded, read-only library with QEMU and real Pi fixtures plus truncated, conflicting and unsupported cases. Derive at least usable memory and UART information in `BootInfo` on hardware. Reconcile these with D1–D4. Any mismatch stops general mapping until the cause is understood.

## Milestone D5 — MMU on Pi 4

Accept [the layout decision](#adr-d5-pi4-memory-layout). Reconcile linker regions, device attributes, firmware reservations, bootstrap and high-half aliases, table ownership, code publication and the actual cache topology. Review privileged image permissions and the [reserved section decision](../../decisions/README.md) before widening write authority.

Carry over applicable B2 and B3 tests. Verify the actual translation and privilege settings, root switch, high-half continuation and UART continuity on the board. Run the A6 exchange and B6 exit with one executing CPU before the multicore matrix. A translation discrepancy blocks D8.

## Milestone D8 — QEMU parity on Pi 4

Start from the [integrated comparison](../../analysis/reports/2026-12-12-pr51-merged-source.md#hardware-handoff) at `c9f97e28c20399f2e90ebbfde4af521801da0604`. Account for every subsequent relevant change. Repeat the virtual controls and the [physical matrix](../../analysis/reports/2026-12-12-phase-c-verification.md#hardware-handoff) on the exact candidate. Define board observables independently of QMP. Run debug and release, relevant console modes and one, two and four CPU configurations. One CPU supplies control cases only.

| Contract | Physical evidence required |
|---|---|
| Reset, A6, B6 | Repeat D7 on the integrated image. Record the EL transition, request and reply, separate EL0 entry, authorized output when enabled, exit and completion with output disabled. |
| C1 and C2 | Verify real startup conduit, membership, rejection, per-CPU stacks and bounds, register ownership, empty-root transitions and local state. Recheck stack use on linked board binaries. |
| C3 | Show non-yielding rotation, timer ownership, full acknowledgement and synchronous and asynchronous register preservation. Preserve cooperative masking on the ordinary path. |
| C4 | Demonstrate cross-core transfer, denied operations, idle wake without timer rescue and bounded stop with a peer holding shared state. |
| C5 | Demonstrate code visibility on each executing CPU, shareability, ordering, access drain, permission reduction, stale-root rejection, delayed completion and safe reuse. Include cache clean and instruction synchronization evidence. |

Retain independent observations, negative controls, deadlines and the [result record](../execution.md#record-a-result). A skipped physical case remains open. Record board-specific performance separately from QEMU.

### Phase D closure

**What the port hands to E.** At D1 list the assumed boot media, reset behavior, clock sources, available controller documentation and any firmware constraints. At D8 mark each assumption observed, contradicted or still open. Include whether the hardware can support the proposed wired transport, independent recovery and persistent state. Route unresolved storage and link questions to E4 and E6, update layout to F5 and trust assumptions to G. Resolve any issue that invalidates D's own parity claim before closure. This inventory confers no device or driver support.

Require the full matrix, reconciled deviations, applicable implementation, security and performance reviews, business review and maintainer approval. D8 can finish independently of E. Repeat the early E scenario at the [integration check](phase-e.md#integration-on-pi-4) before device work. Apply [Tier 2](../../decisions/0004-target-platforms.md) build and release obligations to a supported port.

## ADR ledger for Phase D

> **Identity workflow (2026-10-13).** Under Accepted [ADR-0043](../../decisions/0043-documentation-corpus-consistency.md), each row below defines one stable milestone-plus-purpose planning identity. Assign the actual four-digit number only when filing via [write-adr](../../../.agents/skills/write-adr/SKILL.md); preserve the purpose identity as a historical alias in that record and link its ledger row to the filed ADR. Historical numeric aliases/notes below are evidence, not current allocations or reservations. Acceptance criteria above require the future filed record to be Accepted; the planning identity itself has no ADR status or implementation authorization.

| Planned identity | Purpose | Milestone | Historical aliases / notes |
|-----|---------|----------------|------|
| <a id="adr-d1-pi4-boot-flow"></a>ADR-D1-pi4-boot-flow | Pi 4 boot flow | D1 | Historical aliases (superseded 2026-10-13): ADR-0042; renumbered 2026-05-22, was ADR-0032 (collided with the live Accepted ADR-0032 endpoint-rollback-and-cancel-recv; Phase D shifted above Phase C's new ceiling) |
| <a id="adr-d2-gic400-register-layout"></a>ADR-D2-gic400-register-layout | GIC-400 register layout | D2 | Historical aliases (superseded 2026-10-13): ADR-0043; renumbered 2026-05-22, was ADR-0033 (reserved by phase-b.md §B5 ledger for the kernel high-half migration) |
| <a id="adr-d3-pi4-console"></a>ADR-D3-pi4-console | Pi 4 console choice (PL011 vs. mini-UART) | D3 | Historical aliases (superseded 2026-10-13): ADR-0044; renumbered 2026-05-22, was ADR-0034 (reserved by phase-b.md §B5 ledger for kernel-image section permissions) |
| _(none)_ | D4 — ARM generic timer on Pi 4 | D4 | Use the existing timer contract. [ADR-0056](../../decisions/0056-pinned-timer-handles.md) specifically covers QEMU. Review any new ownership or routing decision before changing the contract. |
| <a id="adr-d5-pi4-memory-layout"></a>ADR-D5-pi4-memory-layout | Pi 4 memory layout | D5 | Historical aliases (superseded 2026-10-13): ADR-0045; renumbered 2026-05-22, was ADR-0035 (collided with the live Accepted ADR-0035 physical-memory-manager) |
| <a id="adr-d6-dtb-parsing"></a>ADR-D6-dtb-parsing | DTB parsing scope | D6 | Historical aliases (superseded 2026-10-13): ADR-0046; renumbered 2026-05-22, was ADR-0036 (avoids the ADR-0036 supersession slot reserved for the GICv2/no-IOMMU decision) |

The former tentative-number workflow is superseded by the dated identity workflow above; filed ADR numbers remain stable history per [ADR-0013](../../decisions/0013-roadmap-and-planning.md).

## Open questions carried into Phase D

| Owner | Evidence that settles the question |
|---|---|
| D1 | Exact revision range, boot mode and allowable prerequisites with authoritative references. Limit claims to configurations actually exercised. |
| D3 | Controller and adapter compatibility, pins, clock and terminal settings recorded for the target. |
| D7 | Which firmware assumptions hold on the named board, evidenced by the capture and reproducible manifest. |
| D8 | Secondary start, coherence and timing verified by paired board observations. Revisit incompatible HAL assumptions by decision. |

## Resolved

[ADR-0058](../../decisions/0058-hardware-and-service-milestones.md) withdraws the previous inference that ADR-0004 authorized bundling closed firmware. No proprietary blobs in the Tyrne build, staging directory or [release artifacts](../../standards/release.md#security-gates). D1 must identify a compliant configuration and any external prerequisites before support is claimed.

## Reading the July inventory

The historical text below preserves old file positions and suggested fixes. Recheck the exact current sources before adoption. Assign each applicable finding a verified disposition in the owning milestone review.

| Original group | Current decision point |
|---|---|
| Privilege and register hygiene | D1 checks initial state, stack and FP access before Rust. D8 repeats the [SVC](../../decisions/0048-svc-fp-state-preservation.md) and asynchronous preservation checks. |
| MMU and TLB | D5 reconciles descriptors, permissions and the [activation contract](../../decisions/0051-pinned-core-state.md). D8 requires [physical completion](../../decisions/0054-shared-translation-completion.md). |
| Boot and controller | D1 and D7 check image paths and release bounds. D3 tests bounded transmit. D2 and D4 check private priorities, source, acknowledgement and timer identity. |
| Tooling and polish | Reuse [B.2 dispositions](../../analysis/tasks/phase-b2/README.md) where the source matches. Re-evaluate board-specific differences, audit entries, test coverage and benchmark profiles before D8. |

## Review-derived work items (2026-07-15 full-repository review)

> **Historical inventory.** These findings describe the July source. Reconcile them against the [C closure record](../../analysis/reports/2026-12-12-pr51-merged-source.md) at the corresponding hardware milestone. The current QEMU paths already have dedicated checks for returning register state, activation, timer ownership and full SGI acknowledgement. Physical qualification remains due.

The 2026-07-15 full-repository review turned up a cluster of aarch64 hardware-correctness findings in `hal/` and `bsp-qemu-virt/` that are, without exception, **silent on QEMU `virt`** — the emulator either doesn't model the trapping/timing/register behaviour precisely enough to expose them, or the current single-task/single-core demo workload never exercises the code path that would. None of them have caused an observed failure to date. All of them are the kind of gap that turns into a boot hang, a silent data leak across an address-space or privilege boundary, or a hard-to-diagnose corruption the first time the same code runs against real GIC-400/PL011/MMU silicon on a Pi 4 — several are explicitly inherited wholesale by `bsp-pi4` per Milestone D5's "inherits VMSAv8 from QEMU's impl" and Milestone D2's "differs from `bsp-qemu-virt`'s GICv2 only in base addresses and board specifics." They are grouped below into three epics and must be resolved as part of Phase D hardware bring-up, not deferred past it. A **Polish & excellence** subsection follows with the review's non-defect quality findings routed to this phase.

### Epic 1 — Privilege-boundary register hygiene

EL2→EL1 drop and EL0/EL1 trap-frame handling that omit or under-specify register scrubbing. QEMU's emulated core never faults on an unset CPTR_EL2 and never surfaces FP/SIMD state corruption across a trap in the current single-task demo; real silicon will not be as forgiving, and Phase C's preemption/multi-task work (validated on Pi 4 in Milestone D8) is exactly the workload that would first expose a leak here.

- **[🟠 HIGH]** `ContextSwitch::init_user_context`'s trait-level contract omits the security-critical register-scrub obligation that ADR-0037 identifies as HIGH severity.
  - Location: `hal/src/context_switch.rs:84-121`
  - Action: Add an explicit bullet to `init_user_context`'s `# Safety` section (or a new normative `# Implementor contract` subsection, since this is an obligation on implementations, not callers) stating that implementations must scrub every EL0-readable register not part of the explicit `(user_entry, user_sp)` hand-off — GPRs, SIMD/FP registers, and FPCR/FPSR/TPIDR_EL0/TPIDRRO_EL0 — before dropping to EL0, so no EL1 kernel state (pointers, stack addresses, capability data) is disclosed to userspace. Today this fact is recoverable only by archaeology through ADR-0037's revision history and the BSP's unsafe-log entry; it needs to be durable and discoverable in the one contract every future BSP author (starting with whoever writes `bsp-pi4`'s context-switch code) is expected to read.
  - Gates: Milestone D1 (`bsp-pi4` scaffolding mirrors `bsp-qemu-virt`'s context-switch structure) and Milestone D8 (preemption/multi-task validation on hardware).

- **[🟠 HIGH]** CPTR_EL2 is never initialized before the EL2→EL1 drop, unlike HCR_EL2/SPSR_EL2/ELR_EL2, which are all explicitly pinned.
  - Location: `bsp-qemu-virt/src/boot.s:64-98 (el2_to_el1)`
  - Action: Add an explicit CPTR_EL2 write inside `el2_to_el1`, before the `eret` — e.g. `mov x0, #0x33ff` / `msr cptr_el2, x0` — clearing TFP so FP/SIMD is never trapped to EL2 (RES1-safe for the pre-SVE register format). Document the choice the same way HCR_EL2/SPSR_EL2 are documented, and add an ADR-0024 addendum or audit-log note since this sits in the same UNSAFE-2026-0017-audited block.
  - Gates: Milestone D1 — `bsp-pi4/src/boot.s` is scaffolded by mirroring `bsp-qemu-virt/src/boot.s`; fix this in the source before it is copied into a second BSP.

- **[🟠 HIGH]** The IRQ trap frame never saves/restores FP/SIMD register state, despite CPACR_EL1 explicitly enabling untrapped FP/SIMD and the codebase's own boot comment admitting the compiler emits NEON in ordinary (non-float) code.
  - Location: `bsp-qemu-virt/src/exceptions.rs:47-112 (TrapFrame)`, `bsp-qemu-virt/src/vectors.s:115-160 (tyrne_irq_curr_el_trampoline)`; root cause enabled at `bsp-qemu-virt/src/boot.s:109-116`.
  - Action: Carry the C3 IRQ policy onto the hardware BSP. Preserve all live FP/SIMD state across asynchronous interruption or enforce the C3 restriction. Verify actual IRQ delivery and the selected contract on Pi 4.
  - Gates: Milestone D8 (preemption/multi-task IPC on hardware is the first workload likely to interleave FP/SIMD-touching code across an IRQ).

- **[🟠 HIGH, opening review]** Exception trampolines omitted SIMD-FP preservation despite FP/SIMD being usable at EL0 and EL1. [ADR-0048](../../decisions/0048-svc-fp-state-preservation.md) addresses synchronous returning SVCs on QEMU. [C3](phase-c.md#milestone-c3--preemptive-scheduler-with-timer-tick) gates asynchronous protection on QEMU before preemption. D8 verifies both paths on hardware.
  - Location: `bsp-qemu-virt/src/vectors.s:127-160 (tyrne_irq_curr_el_trampoline)` and `bsp-qemu-virt/src/vectors.s:195-253 (tyrne_sync_trampoline)`.
  - Action: Verify the complete synchronous preservation described in UNSAFE-2026-0029 and the C3 asynchronous contract on hardware, including the required EL2 setup. Measure the resulting trap-stack budget on Pi 4.
  - Gates: Milestone D8, same rationale as above; overlaps directly with the IRQ trap-frame finding.

- **[⚪ LOW]** `context_switch_asm` saves/restores d8-d15 (FP data) but never FPCR/FPSR (FP control/status).
  - Location: `bsp-qemu-virt/src/cpu.rs:372-423 (context_switch_asm)`; cf. `Aarch64TaskContext` at `cpu.rs:298-329`.
  - Action: Either add `fpcr`/`fpsr` fields to `Aarch64TaskContext` and save/restore them alongside d8-d15 (cheap: two more registers), or explicitly document in the struct's doc comment that kernel-level cooperative tasks are assumed never to modify FPCR/FPSR, so the omission is a documented invariant rather than an unexamined gap.
  - Gates: Milestone D1/D8 — same register-hygiene sweep as the two HIGH trampoline findings above; fix together.

### Epic 2 — MMU & TLB hardware correctness

Descriptor construction, activation ordering, and walk/translate logic in the shared VMSAv8 code that `bsp-pi4`'s `Mmu` impl will inherit near-verbatim per Milestone D5. QEMU's TLB/MMU emulation tolerates orderings and omissions that real Cortex-A72 silicon may not.

- **[🟠 HIGH, historical diagnosis corrected 2026-12-12]** `Mmu::activate` needs a verified root/ASID switching protocol; the original diagnosis conflated root replacement with descriptor break-before-make.
  - Location: `bsp-qemu-virt/src/mmu.rs:227-243 (QemuVirtMmu::activate)`
  - Current action (2026-12-12): Withdraw the unproved flush-before-install recipe. It does not establish that speculative fills cannot repopulate an outgoing translation while its root is still reachable. Review root/ASID switching separately from descriptor break-before-make against the applicable Arm architecture, compiler-ordering and IRQ/FIQ exclusion rules. [C2/T-080](../../analysis/tasks/phase-c/T-080-establish-per-core-task-ownership.md) requires that local protocol before concurrent dispatch; C5 extends remote scope/completion. D5 must validate the selected protocol on hardware before inheriting it. See [PC-04](../../analysis/reviews/business-reviews/2026-12-12-phase-c-preflight.md#pc-04--high-the-proposed-activation-reorder-is-unproved-and-conflates-two-operations); no instruction reorder is authorized by this plan.
  - Gates: C2/C3 before concurrent QEMU task dispatch, and D5 before the second BSP adopts this MMU path. Preserve the current sequence until the architecture-reviewed replacement, if needed, has linked and runtime evidence.

- **[🟡 MEDIUM]** Descriptor validity/table/AF bit constants are module-private in HAL, forcing a byte-for-byte duplicate copy in the BSP walker.
  - Location: `hal/src/mmu/vmsav8.rs:221,229-233` (cf. `bsp-qemu-virt/src/mmu.rs:63-65,366,371,380,533,549,592,604`)
  - Action: Make `DESC_VALID_BIT`, `DESC_TABLE_OR_PAGE_BIT`, and `DESC_AF_BIT` (and, for consistency, `DESC_NG_BIT`/`DESC_PXN_BIT`/`DESC_UXN_BIT`) `pub const` in `hal/src/mmu/vmsav8.rs`, matching the treatment already given to the OA masks. Delete the duplicate declarations in the BSP and import the HAL constants instead, so there is exactly one textual definition of every VMSAv8 descriptor-field bit position in the codebase — important before a second BSP (`bsp-pi4`) needs its own copy of the same walker.
  - Gates: Milestone D5.

- **[🟡 MEDIUM]** `flags_to_descriptor_bits` has no defense-in-depth guard against `USER | WRITE | EXECUTE` (a user-writable-and-executable mapping).
  - Location: `hal/src/mmu/vmsav8.rs:342-350` (cf. `hal/src/mmu/mod.rs:559-564`)
  - Action: Extend the documented `InvalidFlags` contract (and whichever layer enforces it — currently the BSP's `map()`) to also reject `USER | WRITE | EXECUTE`, or at minimum add a `debug_assert!` in `flags_to_descriptor_bits` flagging the combination, closing the gap before any syscall surface can reach it. Kernel-only WRITE+EXECUTE (the existing, ADR-0034-blessed bootstrap RWX block mapping) must remain unaffected — scope the new check to the USER-tagged case specifically.
  - Gates: Milestone D5.

- **[⚪ LOW]** `DescriptorBits` has fully public, unvalidated fields; the silent-truncation hazard documented for `pa` is undocumented and untested for `attr_idx`/`ap`/`sh`.
  - Location: `hal/src/mmu/vmsav8.rs:260-275 (struct)` and `:479-490 (page_descriptor masking)`
  - Action: Either (a) make `DescriptorBits`'s fields non-`pub` with `flags_to_descriptor_bits` as the sole safe constructor, or (b) document the truncation hazard on the struct itself and add a pinning test analogous to `block_descriptor_drops_low_bits_for_unaligned_pa` for out-of-range `attr_idx`/`ap`/`sh`.
  - Gates: Milestone D5.

- **[⚪ LOW]** `mmu_bootstrap` Step 3's SCTLR-enable asm block is marked `options(nomem)`, contradicting the project's own stated rationale for omitting `nomem` on barrier sequences.
  - Location: `bsp-qemu-virt/src/mmu_bootstrap.rs:246-261 (mmu_bootstrap, Step 3 asm block, options at line 258)`
  - Action: Drop `nomem` from Step 3's asm options (matching Step 2's already-justified pattern), or, if `nomem` is intentional, add a comment explaining why reordering across the SCTLR-enable point is safe here and why that reasoning differs from Step 2's. Treat as unverified-in-codegen (no cargo/objdump available for the static review) but apply the conservative fix per CLAUDE.md's "when in doubt, the conservative option wins."
  - Gates: Milestone D5.

- **[⚪ LOW]** `docs/audits/unsafe-log.md` and `mmu.rs`'s own module doc describe an obsolete (pre-T-022) instruction sequence for `QemuVirtMmu::activate`.
  - Location: `bsp-qemu-virt/src/mmu.rs:9-14 (module doc)`; `docs/audits/unsafe-log.md:473-501 (UNSAFE-2026-0023 entry)`
  - Action: Append a dated Amendment to UNSAFE-2026-0023 documenting `activate()`'s EPD0-clear addition (new MRS/AND/MSR TCR_EL1 + DSB ISHST instructions) and its `options(nostack)` (no `nomem`) choice with rationale; update `mmu.rs:9-14`'s summary to match the current sequence. Reconcile it against the verified root-switch protocol above and the current audit entry; no reorder is presumed. Record only actual source changes and their evidence.
  - Gates: Milestone D5.

- **[⚪ LOW]** `Mmu::translate` cannot resolve any VA inside a block-mapped region — it returns `MmuError::BlockMapped` instead of decoding the block.
  - Location: `bsp-qemu-virt/src/mmu.rs:326-388 (translate)`, specifically the `walk_or_alloc_table(..., unmap=true)` reuse at lines 348-357.
  - Action: Extend `translate()` to detect a block descriptor at L1/L2 and decode it directly using the appropriate `BLOCK_OA_MASK` (already exported from `vmsav8.rs`) plus the VA's sub-block offset, calling the existing `descriptor_bits_to_flags` (bit-position-compatible with both block and page descriptors). At minimum, document the current block-mapped-region limitation prominently in `translate()`'s doc comment.
  - Gates: Milestone D5.

- **[⚪ LOW]** `unmap`'s L3-leaf validation checks only the Valid bit, not the reserved/page bit that `translate()` checks.
  - Location: `bsp-qemu-virt/src/mmu.rs:529-544 (walk_and_install_leaf, unmap branch)`
  - Action: Add the same `(existing & DESC_TABLE_OR_PAGE_BIT) == 0 -> NotMapped` check to the unmap branch of `walk_and_install_leaf` for defense-in-depth and consistency with `translate()`'s stricter validation.
  - Gates: Milestone D5.

### Epic 3 — Boot & GIC on real silicon

The remaining HAL/BSP hardware findings: GIC-400 register-programming completeness, boot-time sanity checks that are compiled out in release, and console/build hygiene. Milestone D2's GIC-400 impl and Milestone D1/D7's boot path inherit these patterns directly.

- **[🟡 MEDIUM]** `high_half_alias` (`main.rs:800-808`)'s boot-time sanity checks are `debug_assert!`s that release builds silently drop — both the migration-target validity check and the >4 GiB kernel-image PA-mask guard. *(The review filed the migration-target check and the >4 GiB PA-mask guard as two items against the same function; merged here.)*
  - Location: `bsp-qemu-virt/src/main.rs:800-808 (fn high_half_alias)` (cross-ref `Cargo.toml:59-70` `overflow-checks`, `tools/smoke.sh:12-56`)
  - Action: The workspace already treats `overflow-checks` as a security property that must not be dropped for performance; apply the same reasoning to this function's checks — either (a) promote both `debug_assert!`s to unconditional `assert!`s (the function runs exactly twice per boot — negligible cost), or (b) set `debug-assertions = true` in `[profile.release]` for the workspace, consistent with the `overflow-checks` precedent already set two lines above it in the same file.
  - Gates: Milestone D1/D7 — this guards the target of an unconditional `br` mid-boot; Pi 4's boot flow ([ADR-D1-pi4-boot-flow](#adr-d1-pi4-boot-flow)) must not carry a release-mode-silent version of the same hazard. Also Milestone D5 (its [ADR-D5-pi4-memory-layout](#adr-d5-pi4-memory-layout) Pi 4 memory layout): Pi 4's RAM base (`0x0000_0000`) and peripheral window differ from QEMU's, and the 4 GiB PA-mask assumption behind the PA-guard is flagged in `boot.md` as a "forward limit" needing re-validation on real hardware.

- **[🟡 MEDIUM]** `GICD_IPRIORITYR` is never programmed for IRQ IDs 0-31 (SGIs/PPIs, including the timer's own PPI 27) during `init()`.
  - Location: `bsp-qemu-virt/src/gic.rs:188-210 (Step 4, priority loop starts at FIRST_SPI = 32)`
  - Action: Add a small separate loop (or four `write_distributor` calls) in `init()` that programs `GICD_IPRIORITYR0-7` (byte offsets 0..31) to `DEFAULT_PRIORITY_BYTE` as well, before the distributor is enabled — 8 extra word writes at boot, closing the gap between the doc comment's stated intent and actual behavior.
  - Gates: Milestone D2 directly — Pi 4's GIC-400 `IrqController` differs from QEMU's GICv2 impl "only in base addresses and board specifics," so this omission would otherwise carry straight into `bsp-pi4/src/irq.rs`.

- **[🟡 MEDIUM]** Unbounded, interrupt-masked UART TX-FIFO poll turns `console_write` into a system-wide stall vector.
  - Location: `bsp-qemu-virt/src/console.rs:78-84` (root cause), compounded by the masked-IRQ invariant documented at `bsp-qemu-virt/src/syscall.rs:118-119`.
  - Action: Bound the poll — add an iteration/time cap in `write_bytes` that drops remaining bytes once exceeded (consistent with ADR-0007's own "best-effort... dropping bytes... is preferable to deadlocking" philosophy) — and/or enforce a hard per-syscall byte cap before the chunk loop in `sys_console_write`. Currently Medium rather than High because `console_write` is debug-gated out of release builds and v1 ships one demo task, but this becomes reachable the moment a second task gets a console capability or a future ADR lifts the debug gate — and Pi 4's PL011 (Milestone D3) has different, board-specific FIFO drain timing than QEMU's pre-initialized model, so the stall duration is not validated by QEMU testing alone.
  - B.2 disposition: [T-039](../../analysis/tasks/phase-b2/T-039-console-write-bounded-spin-and-length-cap.md) adds a finite QEMU poll and a 4,096-byte syscall cap. The Pi 4 console must honor [ADR-0007's finite-wait contract](../../decisions/0007-console-trait.md#2026-12-12--bounded-diagnostic-submission) with a board-appropriate budget. Normal QEMU smoke does not establish hardware timing.
  - Gates: Milestone D3.

- **[🟡 MEDIUM]** The `perf-bench` feature has zero automated build/run coverage; existing tooling structurally cannot validate it.
  - Location: `bsp-qemu-virt/Cargo.toml:24` (feature def); `.github/workflows/ci.yml:140-143` (kernel-build job); `tools/smoke.sh:110`.
  - Action: Add a `kernel-build-perf-bench` CI step/job that runs `cargo +$NIGHTLY_PIN build --target aarch64-unknown-none -p tyrne-bsp-qemu-virt --features perf-bench` (and the matching clippy invocation) so a breaking change to the bench module goes red. Separately, give `tools/smoke.sh` a `--features <list>` passthrough and either an alternate `--done-marker` string or auto-detection of perf-bench builds.
  - Gates: Milestone D8 (hardware-parity validation tooling should not have a blind spot the CI already has).

- **[⚪ LOW]** `init()`'s SPI priority/target loop bound trusts the hardware-reported `GICD_TYPER` line count unclamped, unlike `enable()`/`disable()`'s hard-asserted `GIC_MAX_IRQ` bound.
  - Location: `bsp-qemu-virt/src/gic.rs:160-167 (irq_count derivation)` vs. `gic.rs:317-322 / 342-348 (enable/disable asserts against GIC_MAX_IRQ = 1020)`
  - Action: Clamp `irq_count = irq_count.min(GIC_MAX_IRQ as usize)` right after deriving it from `GICD_TYPER`, so `init()` and `enable`/`disable` share the same upper bound. This matters more on real GIC-400 than on QEMU's emulated distributor, where `GICD_TYPER`'s reported line count is whatever the emulator author chose rather than a value that can genuinely vary by SoC revision.
  - Gates: Milestone D2.

- **[⚪ LOW]** `TIMER_IRQ_ID` is duplicated between `exceptions.rs` and `cpu.rs` with no compile-time cross-check.
  - Location: `bsp-qemu-virt/src/exceptions.rs:32-36 (TIMER_IRQ_ID: u32 = 27)` and `bsp-qemu-virt/src/cpu.rs:49 (TIMER_IRQ: IrqNumber = IrqNumber(27))`
  - Action: Either define the constant once (e.g. in `gic.rs` or a small shared `irq_ids` module) and import it from both sites, or add `const _: () = assert!(TIMER_IRQ_ID == crate::cpu::TIMER_IRQ.0);` next to one of the two definitions. Pi 4's PPI routing for the generic timer (Milestone D4) is a different line number in principle, so this pattern needs to not silently drift a second time when `bsp-pi4` defines its own copy.
  - Gates: Milestone D2/D4.

- **QEMU action completed in C4.** The original GICv2 review found that masking IAR down to an interrupt ID lost the SGI source. [ADR-0053](../../decisions/0053-cross-core-ipc.md) now covers directed SGIs on QEMU virt.
  - Location: `bsp-qemu-virt/src/gic.rs:364-376` / `:369-370` (`acknowledge`) and `:378-385` (`end_of_interrupt`); `hal/src/irq_controller.rs:13 (IrqNumber)`.
  - The HAL retains the full acknowledgement token for matching EOIR. Spurious special IDs receive no EOI. The hardware qualification below remains open.
  - Note: the review's historical quotation "ADR-0043, roadmap C4" names the eventual SGI/IPI decision, now [ADR-C4-cross-core-wakeup](phase-c.md#adr-c4-cross-core-wakeup). It is distinct from Phase D's GIC-400 register-layout decision, [ADR-D2-gic400-register-layout](#adr-d2-gic400-register-layout). T-054/Accepted [ADR-0043](../../decisions/0043-documentation-corpus-consistency.md) resolves the old numeric collision by purpose; the quoted old number is evidence, not an allocation.
  - Gate at D8 for a baseline including directed notifications. Verify target identities, source bits and full acknowledgement on each CPU.

- **[⚪ LOW]** Reported per-op perf-bench numbers never disclose build profile, even though the default toolchain path is `dev` (opt-level=1), not `release`.
  - Location: `bsp-qemu-virt/src/perf_bench.rs:367-374 (ctx-switch banner)`, `:390-397 (IPC banner)`, `:531-536 (EL0 banner)`.
  - Action: Have `build.rs` forward Cargo's own `PROFILE`/`OPT_LEVEL` env vars via `println!("cargo:rustc-env=TYRNE_BUILD_PROFILE={}", std::env::var("PROFILE").unwrap())`, then have `perf_bench.rs`'s three banners include `env!("TYRNE_BUILD_PROFILE")` (or at minimum `cfg!(debug_assertions)`) in the printed line, mirroring `perf-harness.sh`'s existing convention. This matters for Phase D because Pi 4 vs. QEMU timing comparisons (Milestone D8) are meaningless if the profile isn't recorded alongside the number.
  - Gates: Milestone D8.

- **[⚪ LOW]** `build.rs`'s userland-image existence check is unconditional even though it serves only the non-bench (production demo) path.
  - Location: `bsp-qemu-virt/build.rs:28-35`; `bsp-qemu-virt/src/main.rs:375`.
  - Action: Either (a) gate `USERSPACE_IMAGE` (and related constants, if perf-bench-dead too) behind `#[cfg(not(feature = "perf-bench"))]` in `main.rs` and make `build.rs`'s assert conditional on `CARGO_FEATURE_PERF_BENCH` being unset; or (b) if the coupling is intentional, say so explicitly in a doc comment.
  - Gates: Milestone D1/D7 (bsp-pi4's own build.rs will need the same decision made, not re-derived from scratch).

- **[⚫ INFO]** `boot.s` comment overstates that the BSS-zero loop involves NEON instructions.
  - Location: `bsp-qemu-virt/src/boot.s:109-116`.
  - Action: Tighten the comment to say "...before the first NEON instruction the compiler may emit in Rust code (`kernel_entry` and beyond)" and drop the "BSS zeroing" clause, since the explicit hand-written loop never uses NEON.
  - Gates: Milestone D1 (boot.s is mirrored into `bsp-pi4`; fix the comment at the source).

### Polish & excellence

Non-defect quality findings from the 2026-07-15 full-repository review, condensed into grouped bullets. None are dropped from the source list of 28.

- **HAL trait-contract precision** (documentation-only, zero runtime cost, all in `hal/`): state explicitly that `IrqController` performs no capability/authorization checking of its own (matches CLAUDE.md's no-ambient-authority rule); spell out that `IrqState` captures the full D/A/I/F mask, not just IRQ, ahead of a future RISC-V/PLIC HAL implementer who won't have aarch64's DAIF vocabulary to fall back on; add an explicit non-aliasing bullet to `ContextSwitch::context_switch`'s `# Safety` section; clarify `Console`'s "avoid blocking indefinitely" language against expected UART FIFO-full spin loops (directly relevant to Pi 4's PL011, which is flakier than QEMU's pre-initialized model); give BSPs a shared IRQ-range validation policy instead of each choosing independently (QEMU's GICv2 panics on out-of-range; nothing stops `bsp-pi4` from silently no-op'ing the same case); cross-reference ADR-0037's DAIF-at-EL0 masking directly from `vectors.s`; consider echoing FPCR/FPSR/NZCV-adjacent state explicitly in the `# Safety`/audit-log entries for the two live trampolines (would have caught the Epic 1 FP/SIMD gap by construction).

- **Constants, duplication, and type-safety hygiene**: mark `DescriptorBits` `#[non_exhaustive]` (consistent with `MmuError`'s own treatment in the same crate); derive `TABLE_NLA_MASK` from `PAGE_OA_MASK_L3` instead of retyping the identical literal; use the workspace's `VirtAddr` newtype for `Pl011Uart::base` instead of raw `usize`, making the "must be mapped for kernel access" contract compiler-checked — directly useful when `bsp-pi4/src/console.rs` (Milestone D3) writes its own PL011 driver against the same trait; add `publish = false` to `bsp-qemu-virt/Cargo.toml` (and other bare-metal-only crates, including the forthcoming `bsp-pi4`); unify or cross-reference the two independent warm-up constants `WARMUP`/`EL0_WARMUP` (both = 256) with a one-line "kept equal by convention, not coupling" note; extend the compile-time layout-guard pattern (`const _: () = assert!(...)`) already used for `TrapFrame`/`SyscallTrapFrame`/`Aarch64TaskContext` to the four bootstrap page-table frame declarations, which are the one remaining ABI-shaped fact without one.

- **Fail-stop verification and defense-in-depth polish**: add a `debug_assert!` second line of defense in `descriptor_bits_to_flags` for the caller-validated V/page/AF bits; promote the migration-target check to an unconditional `assert!` (echoes the Epic 3 finding above — same fix, same file); teach `translate()` to decode block descriptors (echoes the Epic 2 finding above); give `panic_entry` a small `ESR_EL1.EC` decode table (cheap, no allocation, already anticipated as a deferred follow-up in `unsafe-log.md:406` — pays for itself the first time a Phase C/D bring-up bug lands in this exact panic path); state explicitly that `CNTVCT_EL0` reads carry no ISB barrier and that the skew is bounded and negligible at N=50,000 round-trips; add a host-side decode assertion for `BENCH_EL0_IMAGE`'s hand-assembled bytes (a `const fn` compile-time assertion matching each 4-byte word against its documented encoding, in the style of the existing `N_*_ROUNDTRIPS` non-zero guard).

- **Boot-path and audit-log bookkeeping**: run a dedicated audit-log sweep for the T-022 `kernel_entry`/`kernel_main_high` split — UNSAFE-2026-0028 is confirmed stale in its header fields, and 0001/0010 still say `kernel_entry` for what are now largely `kernel_main_high`-resident operations, a pattern that has recurred at least three times and is more efficiently fixed in one sweep; expand the crate-level doc comment to cover the T-028 EL0 task, since roughly half of `kernel_main_high`'s current logic (loader, AS/Task cap resolution, `add_user_task`, `USER_TASK_TABLE`) exists to run a real EL0 program and the module doc gives no signal of that; record the actual T-028-era boot dispatch order in `docs/architecture/boot.md` or the sched module doc, since it is an emergent, non-local result of three independently-reasonable pieces of code; convert the ASCII "Memory map at boot" diagram in `boot.md` to an inline Mermaid diagram (per [documentation-style.md](../../standards/documentation-style.md)'s Mermaid-only rule), reflecting the T-022/ADR-0033 link-high/load-low reality and **replacing** — not duplicating — the ASCII version (two sections of the same document currently disagree on the level of detail; also tracked under Phase B.2 Track B.2-2's `boot.md`-diagram finding); add a small script/lint that cross-checks `unsafe-log.md` entries against the asm/unsafe blocks they claim to cover (a grep-based CI check flagging an asm `!` line-count change with no corresponding new Amendment date) to preserve the audit trail's credibility going forward, including through Phase D's own new `bsp-pi4` unsafe blocks.

- **Code-size and test-quality polish** (run-once boot paths, negligible runtime impact): the BSS-zero loop could use `DC ZVA` or a NEON pair-store for boot-time code-size/perf polish; `enter_el0`'s manual 61-instruction GPR/vector-register zeroing sweep could shrink via a small loop; verify the root/ASID activation protocol before a second BSP adopts it (the dated Epic 2 correction withdraws the old instruction recipe and separates descriptor break-before-make); extract `syscall_entry`'s frame-to-struct marshalling into small, pure, host-testable functions (e.g. `args_from_words`/`write_resume_words`) so a register-order transposition is caught at `cargo test` time rather than by reading a QEMU trace — the highest-value item in this group given it covers the widest untrusted-input surface in the system.

---

Covers all 25 routed review findings (23 after merging 2 near-duplicate pairs — the GICv2 CPU-ID/EOI items and the `high_half_alias` release-`debug_assert!` items) + 28 polish items routed to this phase.
