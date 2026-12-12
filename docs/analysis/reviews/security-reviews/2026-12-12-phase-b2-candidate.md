# Security review 2026-12-12 — Phase B.2 integration candidate

- **Scope:** The CI, documentation and kernel changes between the pre-bridge source `400dec0` and executable candidate `c3b9a194b880f3cebe589ba25ffb0c8917cc1082`.
- **Trigger:** Phase B.2 candidate review before maintainer integration.
- **Reviewer:** Implementing agent's consolidated assessment, with the independent source reviews linked in the [verification packet](../../reports/2026-12-12-phase-b2-verification.md).
- **Evidence:** Native ARM64 host, pinned nightly, QEMU single-core and reviewed source. The final integration verdict remains tied to the candidate proof and its two review rounds.

## 1. Capability correctness

The capability table shares the bounded Arena and preserves handle bits, generation validation, free-list ordering, rights, depth and derivation links. T-058 compared 32,768 operations against the earlier representation under seeded characterization. T-059 pins stale-before-kind-before-rights order. Transfer keeps the moved endpoint capability's object and rights, and the supported public endpoint reuse path drains the message before reclamation. No new capability kind or authority is granted to the default EL0 task. [Arena and derivation review](2026-12-12-phase-b2-step5.md), [resolution review](2026-12-12-phase-b2-step6.md), [IPC lifecycle review](2026-12-12-phase-b2-step10.md).

The finite `u32` generation limit is explicit in ADR-0014 and ADR-0016. A future lifecycle that makes sustained slot reuse reachable must revisit this property. Existing copy, derive and revoke checks are maintained. Cross-table revocation continues under ADR-0023's existing behavior and follow-up boundary.

## 2. Trust boundaries

Production SVC binds only the current task's registered table, window and generation-resolved address space. Missing context uses a write-once empty capability table and a zero-length window. Yield and exit in that state return `NoCurrentTask`. Syscall numbers and status blocks are compile-time checked. Debug and release builds default to the same feature-disabled contract. Explicit console intent makes syscall 5 reachable, and only its matching BSP seeding grants DebugConsole/CONSOLE_WRITE. [Binding review](2026-12-12-phase-b2-step6.md), [feature and ABI review](2026-12-12-phase-b2-step8.md).

Authority is validated before the 4,096-byte size cap and any address lookup or output. A length check and full request probe precede any sink effect. A kernel or DEVICE page is rejected. Each 256-byte loop iteration revalidates its window and permissions against a fresh translation. Generic copying uses its full probe and separate final walk, adding WRITE for copy-out. The paired measurement uses a private console-only table, an exactly two-page boot-owned window and no current-task identity. The real benchmark EL0 task receives an empty table. [Console and page review](2026-12-12-phase-b2-step2.md), [EL0 and diagnostic review](2026-12-12-phase-b2-step9.md).

## 3. Memory safety

The user wrapper's x2 input/output contract matches the saved-frame return path. AArch64 trap structures assert assembly offsets, size and alignment. Direct-map conversions, root tokens and stack parameters use typed addresses at the affected APIs. The 4 KiB QEMU walker verifies its address bounds and invalid leaf shape. Root-bound flush tokens issue a current-core invalidation only for the matching live root. A mismatch after a committed edit forces conservative full local invalidation before reporting success or returning a removed frame. This preserves ownership even when the HAL returns an unexpected token. [Register review](2026-12-12-phase-b2-step1.md), [flush review](2026-12-12-phase-b2-step3.md), [layout review](2026-12-12-phase-b2-step4.md).

The provider and MMU traits make the backing, initialization and mutation guarantees implementation obligations. PMM ownership and reclaim rules require exclusive live direct-map backing and completion of previous uses. The copy calls require initialized USER backing disjoint from live kernel buffers. Real dispatch holds the single-core masked context through validation and the last copy. Deferred Phase C policy covers in-flight read/write backing against another core's edits. Scheduler registration rejects invalid EL0 stack geometry before initialization and rejects full capacity before publishing either an EL1 or an EL0 task. No live task slot is reused today. Future reclamation must clear all references, including blocked handles in `task_handles`. [Memory contract review](2026-12-12-phase-b2-step7.md), [scheduler and audit review](2026-12-12-phase-b2-step10.md).

## 4. Kernel-mode discipline

The PL011 uses a shared budget of 1,024 full FIFO observations per submitted slice. No further write occurs after exhausting that budget. Best-effort transport may drop bytes after the software has accepted the request. The console's capped staging buffer and finite request count bound one call's software work with IRQs masked. Invalid requests run no output loop. The IRQ vector and StaticCell tag cleanup preserves identical loadable bytes. Actual timer interrupts and idle wake are Phase C tests. [Bounded console review](2026-12-12-phase-b2-step2.md), [readiness security review](2026-12-12-phase-b2-step11.md).

The unsafe log reconciles 33 headings to all source tags. It preserves the original entries and 48 → 92 dated amendments, including the T-069 boot and scheduler proof updates. Miri passed 413 supported host unit tests plus five doctests. This evidence includes checked copy fakes and scheduler transitions. It excludes the bare-metal BSP's raw assembly and MMIO.

## 5. Cryptography

Not applicable. This delivery adds no cryptographic mechanism, entropy path, key material or external crypto code.

## 6. Secrets and logging

The SDK capability word's Debug format redacts its raw token. Smoke records contain the trusted demo's existing kernel markers, addresses and timer samples. Diagnostic metrics add lengths and timing, with the ordinary EL0 table separate. The required feature gate controls the only console write syscall. Test failure diagnostics identify the missing gate or marker.

## 7. Dependencies

The runtime still builds the original workspace crates without a new third-party runtime dependency. Kernel and SDK features govern compile-time selection; they do not add authority to production builds. CI's existing pinned toolchain and declared action dependencies remain visible in the workflow and versioned gate policy. The repository footprint check enforces the approved evidence limits.

## 8. Threat-model impact

The trusted embedded loader and single active core remain essential to v1. Non-SVC EL0 execution faults stop the kernel under the current fault policy. Resource and task teardown remain scoped to the future lifecycle contract. C1 must establish StaticCell sharing, allocator serialization and exclusive same-address-space mutation before starting a secondary. C2/C3 own consistent syscall observation, IRQ, stack and rollback safety. C5 owns backing safety and cross-core invalidation. The Phase E plan owns per-task fault containment. [Readiness index](../../../roadmap/phases/phase-c.md#phase-c-readiness-index).

Four named host cases cover the invalid pointer, page and stale-capability shapes. Four ordinary QEMU variants each verify two EL0-origin SVCs, correct console gating, orderly completion and zero unexpected exceptions. Synthetic traces verify that missing, misleading, reordered and fault markers fail the parser. The candidate evidence does not claim real-MMU rejection for those host shapes, physical-device latency, timer IRQ delivery or SMP correctness.

## Verdict

**Approve for maintainer integration review.** The bounded, trusted, single-core proof and the recorded task evidence meet the local candidate gate. The live hosted workflow and maintainer merge remain separate gates. The scoped deferral for generic frame caching retains its measurable trigger, and Phase C remains under the whole-phase exit gate.
