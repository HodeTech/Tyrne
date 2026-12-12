# Security review 2026-12-12 — C2 core-local ownership design

- **Change:** [ADR-0051](../../../decisions/0051-pinned-core-state.md) for [T-080](../../tasks/phase-c/T-080-establish-per-core-task-ownership.md), R1 at `b7cd13a` with corrections in `762d0dd`, `1e7f15f` and `7fa1e23`. R2 at `7fa1e23` with corrections through `0de7390`.
- **Reviewer:** local_design_r1_security and fresh local_design_r2_security.
- **Risk class:** Security-sensitive proposal. [Separate code review](../code-reviews/2026-12-12-phase-c-local-design.md).

## 1. Capability correctness

R1 required opaque table identity with a fresh checked borrow at each use. A conflicting borrow cannot enter the IPC transaction.

## 2. Trust boundaries

Only a verified execution context can use the empty fallback. A missing or unverifiable root stops before dispatch and ERET, including cooperative resumption.

## 3. Memory safety

R1 required the permanent empty root to lie within the protected linker span, with no writable alias from ordinary mapping. The seal applies to every driver. A same-VA guest checks actual translation replacement. The earlier implementation installed the new root before invalidating. The revised rationale distinguishes that overlap from the outgoing refill risk of a flush-first sequence.

## 4. Kernel-mode discipline

Keep the switch raw after ending local borrows. A fresh EL1 task begins masked. The outgoing frame of a nonreturning transfer has no guard to restore. R2 requires masking before any fatal diagnostic. A peer still entering can finish only bounded local setup and report publication.

## 5. Cryptography

N/A. No new cryptography.

## 6. Secrets and logging

Only CPU 0 emits ordinary diagnostics. No extra user authority or input-dependent output is planned.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

Trusted embedded images remain the boundary. Peer banks do not dispatch in C2. The proposal identifies T-082 for a fresh W+X assessment and a stop protocol before concurrent task execution.

## Verdict

**Approve** the corrected proposal under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md). Implementation, unsafe audit and runtime evidence require their own reviews.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c2-core-local-ownership-design).
