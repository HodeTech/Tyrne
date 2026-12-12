# Security review 2026-12-12 — C1 startup design

- **Change:** [ADR-0050](../../../decisions/0050-qemu-secondary-start.md) at `f696be1`, corrected at `b9b2345`, `3505247` and `349a92e`
- **Reviewer:** c1design_r1_security and c1design_r2_security
- **Separation from code review:** distinct fresh agents in each round, independent of the [design and evidence reviewers](../code-reviews/2026-12-12-phase-c-start-design.md)
- **Unsafe audit cross-reference:** no unsafe operation introduced in this proposal. T-078 and T-079 must reconcile their own changes.

## 1. Capability correctness

OK. Only the BSP coordinator may request the fixed physical entry. No user-facing start capability or grant is introduced. Transfer, duplication and revocation are outside the change.

## 2. Trust boundaries

Flagged in R1 and resolved. Validate full affinity, token, EL, membership and one-shot ownership before stack use. A wrong conduit can cause a synchronous exception. The primary uses a fixed board contract and a nonrecursive failure route. No new user buffer or message enters the kernel.

## 3. Memory safety

Flagged in R1 and resolved. Use the high coherent mapping for the stackless slot claim. Preserve immutable bootstrap children across copied handles. Require one-time initialization and exclusive mutable access beyond the primary identity check. The allocator transaction includes zeroing, rollback and metadata. Never reuse a live stack or startup record.

## 4. Kernel-mode discipline

Flagged in R1 and resolved. Maintain DAIF masking through admission. A finite deadline and poll count cover guest waiting. The host watchdog separately bounds a stuck firmware call. Permit the existing primary IRQ handler to read the published GIC after admission. No interrupt allocation or shared lock across a switch is proposed.

## 5. Cryptography

N/A. No cryptographic protocol, randomness or key material is introduced.

## 6. Secrets and logging

Flagged in R1 and resolved. Peers and startup traps park without formatted output. Bound primary failure output. Record only the required boot evidence without capability values.

## 7. Dependencies

N/A. The proposal introduces no dependency. It names a reference QEMU configuration and requires independent guest qualification.

## 8. Threat-model impact

OK for trusted embedded QEMU execution. Preserve the ADR-0034 and T-067 exposure gates. The proposal does not establish physical cache behavior or peer scheduling safety. The independent reviewer checked architectural principles and retained the existing trust boundary.

## Verdict

**Approve** the corrected design. Round two at `3505247` confirmed the R1 corrections and called out the final Ready-to-park boundary. The [subsequent clarification](../../../decisions/0050-qemu-secondary-start.md#entry-ownership-and-publication) requires an assembly tail and a terminal duplicate decision. Approval covers design only.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c1-startup-design). The recheck also records the exact change through `349a92e`, following the original R2 at `3505247`.
