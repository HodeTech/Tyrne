# Security review 2026-12-12 — C5 shared translation and lifetime design

- **Change:** [ADR-0054](../../../decisions/0054-shared-translation-completion.md) for [T-084](../../tasks/phase-c/T-084-complete-cross-core-memory-protocol.md), R1 at `244334e`, corrected and verified at `19f7492`. Independent R2 from `9d6c69e` through `19f7492`, verified through `d078477`.
- **Reviewer:** memory_design_r1_security and fresh memory_design_r2_security.
- **Risk class:** Security-sensitive proposal. [Separate code review](../code-reviews/2026-12-12-phase-c-memory-design.md).

## 1. Capability correctness

Exact capabilities and live AS generations must authorize edits. No shared mapping capability or privileged physical access reaches the fixed EL0 tasks. The exposure remains separate from the retained scheduler roots.

## 2. Trust boundaries

R1 specified generation tags even on copied values, rejection through fresh drivers and the actual common activation and translation checks. The scoped driver checks the executing affinity and current command, including where Rust requires Send and Sync.

## 3. Memory safety

Drain software users before descriptor changes. Complete hardware break before make. A returning leaf needs both software and hardware completion. A returning root also requires verified detach, a final sweep, no stale authority and exclusive inventory. R2 excluded shared write copies and required an atomic ordering between a stackless abort and release to IPC. Early and late failure cannot produce a successful verdict.

## 4. Kernel-mode discipline

R1 routed readback failure through terminal stop even on one core, required a separate application release and isolated the PMM from all response waits. Sticky failure strands pending storage permanently.

## 5. Cryptography

N/A. No new cryptography.

## 6. Secrets and logging

Use fixed state and timing observations for a trusted QMP observer. Keep live handles and copy contents out of runtime diagnostics.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

No user-selected mappings or executable changes. Revisit the security model and W+X assumptions on the implemented code. No scheduler slot reuse or hardware claim.

## Verdict

**Approve** the corrected proposal under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md). Implementation, unsafe audit and runtime evidence require their own reviews.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c5-shared-translation-and-lifetime-design).
