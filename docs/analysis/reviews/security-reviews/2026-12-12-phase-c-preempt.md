# Security review 2026-12-12 — C3 pinned preemption

- **Change:** [T-082](../../tasks/phase-c/T-082-enable-preemptive-scheduling.md) under [ADR-0052](../../../decisions/0052-pinned-preemption.md). R1 reviewed `8ee2ed6` and verified `02e4a64`. Independent R2 reviewed the cumulative change from `f14d789` through `02e4a64`. Verified through `0ee8c72`.
- **Reviewer:** preempt_r1_security and fresh preempt_r2_security.
- **Risk class:** Security-sensitive. [Separate code review](../code-reviews/2026-12-12-phase-c-preempt.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0043 and 0044 plus amended 0023, 0030, 0036, 0038, 0041 and 0042](../../../audits/unsafe-log.md).

## 1. Capability correctness

No endpoints granted to the ordinary C3 tasks. A valid pinned caller uses its exclusive table. Missing authority takes the empty fallback. Typed transfer preflight and owner checks precede endpoint commit. Exit seals receiver bindings even when a delivery is pending. R1 added an end-to-end transfer preservation witness and dispatcher regression.

## 2. Trust boundaries

Monitor control remains privileged. Ordinary users have no controller or timer access. Entry checks full registration, live root, stack, masks and complete context before dispatch or resume. The R1 no-ack path checks these independently of accounting. An arbitrary exit code no longer determines global failure.

## 3. Memory safety

The primary prepares disjoint leaves before admission. Sealed roots and retained tables keep every reference live. Interrupts never suspend a kernel borrow. Full frame initialization, linked restore checks, SP alignment, guard and emitted chain bounds cover actual execution. R1 verified the corrected entry order and slot identity. R2 included the compiled peer console target.

## 4. Kernel-mode discipline

No asynchronous nesting or transfer with guards held. Terminal stop uses a write-one failure flag, per-owner acknowledgements and a prologue-free terminal tail. A failed CPU never frees its abandoned local state. A missing report cannot authorize reuse. The real-time bound is external to TCG.

## 5. Cryptography

N/A. No new cryptography.

## 6. Secrets and logging

No peer UART authority. QMP reads fixed progress and terminal data for trusted tasks. No credential, capability value or user content is added to runtime diagnostics.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

Retained kernel W+X stays restricted to this trusted workload. No shared application mutation or new untrusted input. The preemptive stop covers private owners only. The R2 checks and corrections are recorded in the paired code review.

## Verdict

**Approve** this corrected T-082 scope. Maintainer integration review remains separate.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c3-pinned-preemption).
