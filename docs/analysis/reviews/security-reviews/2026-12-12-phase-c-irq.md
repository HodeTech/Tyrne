# Security review 2026-12-12 — C3 interrupt qualification

- **Change:** [T-081](../../tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) under [ADR-0052](../../../decisions/0052-pinned-preemption.md). R1 reviewed `69605fb` and verified `d8b9fd2`. R2 independently reviewed the cumulative changes from `a70d0f8` through `d8b9fd2` and verified `e89fba5`.
- **Reviewer:** irq_r1_security and fresh irq_r2_security.
- **Risk class:** Security-sensitive. [Separate code review](../code-reviews/2026-12-12-phase-c-irq.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0040 through 0042 plus the amended legacy sites](../../../audits/unsafe-log.md).

## 1. Capability correctness

The trusted pulse has no capability, callable SVC or user buffer. Controller acknowledgement is single-use and preserves the opaque original IAR. Issuer type plus address excludes equal-address wrappers. Host tests cover this, wrong instances and all four special IDs.

## 2. Trust boundaries

Each admitted CPU validates its affinity and restricts timer, counter, PMU and DAIF controls. R1 replaced reconstructed user entry and stack values with loader output and verified the actual leaf permissions. User input cannot select a privileged return or a bank.

## 3. Memory safety

All 832 bytes are initialized with pinned offsets and the stack guard is read through a private raw pointer. R1 moved publication after SP replacement and installed run fault vectors before peer Ready. R2 verified compiled bounds through the panic helpers and post-release terminal handler against all four executed images. A suspect canary goes to the stackless failure tail.

## 4. Kernel-mode discipline

Interrupts cannot nest. DAIF is masked, the level source is silenced and synchronized before the combined EOI, then rearmed only for a further interval. R2 corrected late-report acceptance on all three observation paths and required prologue-free final publication. Explicit controls verify both sides of the sticky decision point.

## 5. Cryptography

N/A. No new cryptography.

## 6. Secrets and logging

The token does not implement Debug. Only CPU 0 prints fixed test results after completion. Trace and register evidence is restricted to the development workload and contains no user payload or transferable handle.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

The isolated image has no shared mutable application data. Masked local stop and sticky failure invalidate the test. They do not establish machine-wide quiescence. T-082 must prove the complete interim stop and satisfy the outstanding T-067 evidence before exposure.

## Verdict

**Approve** the corrected isolated T-081 QEMU workload. Maintainer integration review remains separate.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c3-interrupt-qualification).
