# Security review 2026-12-12 — C4 cross-core delivery and stop design

- **Change:** [ADR-0053](../../../decisions/0053-cross-core-ipc.md) for [T-083](../../tasks/phase-c/T-083-implement-cross-core-ipc.md), R1 at `7db3e38`, corrected in `d7012b6` and `c8d9f6a`. Fresh R2 from `efd31a3` through `c8d9f6a`, verified through `787aa01`.
- **Reviewer:** wake_design_r1_security and fresh wake_design_r2_security.
- **Risk class:** Security-sensitive proposal. [Separate code review](../code-reviews/2026-12-12-phase-c-wake-design.md).

## 1. Capability correctness

R1 required a closed initial inventory. Distinct endpoint directions cannot delegate. One TRANSFER-only Task root has neither operational authority nor a revocation expectation. Reopen ADR-0023 before a service requires clawback.

## 2. Trust boundaries

Resolve caller-local malformed IPC before competition. A remote sender cannot select the receiving CPU or acquire its mutable table. Preserve one receiver identity through pending, delivery, cancellation, quarantine and retirement.

## 3. Memory safety

Retain the sealed mappings and pinned owner lifetime. A failed partial transaction must strand the lock permanently. A normal return releases a consistent domain. R2 verified that an admitted user cannot direct MMIO and the stable terminal snapshot must exclude late failure.

## 4. Kernel-mode discipline

R1 required a precise setup-release cutoff, armed interfaces, a direct local stop for the initiating CPU and timer-independent stop transport. Completion never acquires the application lock. A withheld report never proves quiescence.

## 5. Cryptography

N/A. No new cryptography.

## 6. Secrets and logging

Fixed per-CPU failure classes and counters exclude capability values, messages and register dumps. No new UART writer.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

R1 required a renewed assessment of privileged W+X and grant exposure before admitting any C4 application. Tests and implementation review remain necessary.

## Verdict

**Approve** the corrected proposal under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md). Implementation, unsafe audit and runtime evidence require their own reviews.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c4-cross-core-delivery-and-stop-design).
