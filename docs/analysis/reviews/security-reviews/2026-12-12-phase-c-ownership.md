# Security review 2026-12-12 — C1 bootstrap ownership

- **Change:** [T-078](../../tasks/phase-c/T-078-establish-bootstrap-ownership.md) at `1849b83`, corrected through `03bad2d`.
- **Reviewer:** ownership_r1_security, then ownership_r2_security at `c550148` and `8abd51a` with verification of `03bad2d`.
- **Separation:** Independent agents in each round, distinct from [ordinary reviewers](../code-reviews/2026-12-12-phase-c-ownership.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0035 and amendments](../../../audits/unsafe-log.md).

## 1. Capability correctness

OK. The registered table stays private to its active caller. Incomplete bindings still use the typed empty fallback. No power or mapping capability was added.

## 2. Trust boundaries

OK. Reset checks all affinity fields before memory. The primary alone reaches the scheduler and primary slots. Both ordinary and measurement paths construct their fallback before dispatch.

## 3. Memory safety

R1 required the adjacent raw accessor proof. R2 identified an older reference lifetime problem at the HAL call. A suspended call could keep both slot arguments borrowed across a later save. The [ADR-0020 rider](../../../decisions/0020-cpu-trait-v2-context-switch.md#revision-notes) and [ADR-0021 rider](../../../decisions/0021-raw-pointer-scheduler-ipc-bridge.md#revision-notes) require raw addresses through the naked stub. The reviewer verified all three projections and the linked save and restore before RET. Frozen physical roots block both low and high edits. The allocator retains exclusive ownership through rollback.

## 4. Kernel-mode discipline

R1 rejected a movable IRQ guard that permitted out-of-order restoration on one core. Only scoped construction remains. R2 verified release before exact mask restoration, bounded acquisition and no guard through a switch. Returning calls carry only the mask value. No task migrates.

## 5. Cryptography

N/A. No cryptographic operations.

## 6. Secrets and logging

OK. A peer panic parks before any console access. The primary uses the bounded UART path. No user-derived diagnostics were added.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

OK for the trusted embedded workload. Single-primary ownership excludes remote task access. The negative guest controls stop before PMM. Per-core task state and asynchronous interrupts require new verification.

## Verdict

**Approve** after the committed corrections. This verdict does not grant human approval or qualify secondary startup.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c1-bootstrap-ownership).
