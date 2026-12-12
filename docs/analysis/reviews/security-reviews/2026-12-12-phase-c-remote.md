# Security review 2026-12-12 — C4 pinned cross-core IPC

- **Change:** [T-083](../../tasks/phase-c/T-083-implement-cross-core-ipc.md) under [ADR-0053](../../../decisions/0053-cross-core-ipc.md). R1 reviewed `9f90c5d` and rechecked `cae5940`. Independent R2 reviewed the cumulative change from `2c2c93f` through `cae5940`. Verification through `984c5d4`.
- **Reviewer:** remote_r1_security and fresh remote_r2_security.
- **Risk class:** Security-sensitive. [Separate code review](../code-reviews/2026-12-12-phase-c-remote.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0045 and 0046 plus amended 0019, 0021, 0035 and 0040 through 0044](../../../audits/unsafe-log.md).

## 1. Capability correctness

Resolve kind, rights and transfer locally before competing. An error leaves the ticket and endpoint unchanged. The live table borrow covers repeated validation and mutation. Exact generation, route and receiver are required. The return ticket has no service relationship or delegation chain. R1 verified sealing and stale rejection after an early exit.

## 2. Trust boundaries

The board alone grants the fixed rights and chooses destinations. Work, stop and qualification use explicit admitted targets. Source validation follows completion of the actual bank token. A logical INTID alone cannot reconstruct the write. User programs execute as normal EL0 tasks with no privileged MMIO.

## 3. Memory safety

The active root, slot, table, stack, owner and window stay pinned. Both linked programs have fixed padded extent with no mutable overlap. Remote cores receive only committed status and version information. The only shared mutable domain is behind the IRQ lock. A failed owner leaves that storage inaccessible. The compiled bounds and peer register checks are recorded in the paired review.

## 4. Kernel-mode discipline

Masked non-nesting entry completes EOI before signal processing. Ordered SGIR follows publication. The retry cutoff checks sticky stop. Stackless stop needs no lock. Normal completion excludes temporary sleep and requires separate all-owner acknowledgement and absence of sticky failure. Failed or abandoned slots cannot be reused.

## 5. Cryptography

N/A. No new cryptography.

## 6. Secrets and logging

Runtime observations use fixed counters and cause classes for a trusted QMP observer. No user payload, secret, register file or capability is formatted on the failure path. One primary owns UART output.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

No new loader trust, executable mapping policy, grant creation or external service. The W+X and revocation gates remain for future expansion. See the paired review for corrections and residual guest assumptions.

## Verdict

**Approve** this corrected T-083 scope. Maintainer integration review remains separate.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c4-pinned-cross-core-ipc).
