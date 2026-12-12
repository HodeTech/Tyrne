# Security review 2026-12-12 — C3 scheduling and interrupt design

- **Change:** [ADR-0052](../../../decisions/0052-pinned-preemption.md) for [T-081](../../tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md), R1 at `dfa195d`, corrections in `a579512`, `609faeb` and `ba915dd`. R2 at `ba915dd` verified through `d8a262d`.
- **Reviewer:** sched_design_r1_security and fresh sched_design_r2_security.
- **Risk class:** Security-sensitive proposal. [Separate code review](../code-reviews/2026-12-12-phase-c-scheduler-design.md).

## 1. Capability correctness

Pending remains a returning result. A reserved receive stays identity-bound through collection and cancellation. R1 required an explicit outcome when a receiver exits with a delivered capability. Quarantine preserves ownership without admitting a second receiver.

## 2. Trust boundaries

R1 required synchronized per-CPU access gates and readback for DAIF, timers and PMU. CPU 0 alone can use the real UART. Peer dispatch has no grant or hardware access.

## 3. Memory safety

Full frames are initialized before lending to Rust. Task and AS generations identify immutable pinned backing. No retained user root can be installed on another owner in C3. R2 distinguishes terminal fixture reports from the T-082 all-owner acknowledgement. A post-cutoff failure before publication invalidates the run even if another CPU already started. The completed but undrained receiver and sender-first queue both retain transferred capabilities.

## 4. Kernel-mode discipline

Bounded masks, no nested interrupted borrows, exact per-CPU IAR completion and a verified setup phase precede user execution. A recurring local timer permits stop even after the last user exits. Terminal release acknowledgements follow the final application access.

## 5. Cryptography

N/A. No new cryptography.

## 6. Secrets and logging

Bound per-core failure observations and keep kernel UART access on the primary. No application payload is required for progress reporting.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

Preserve whole-machine fail-stop and the trusted board boundary. Reassess executable kernel mappings against the implemented workload before enabling concurrent users.

## Verdict

**Approve** the corrected proposal under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md). Implementation, unsafe audit and runtime evidence require their own reviews.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c3-scheduling-and-interrupt-design).
