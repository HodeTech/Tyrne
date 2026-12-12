# Security review 2026-12-12 — C5 shared translation completion

- **Change:** [T-084](../../tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) under [ADR-0054](../../../decisions/0054-shared-translation-completion.md). R1 reviewed `501bdfc` and rechecked `604360d`. Fresh R2 examined `20b6471..604360d` and rechecked `e363155`. The local execution below uses `e363155`.
- **Reviewer:** memory_r1_security and fresh memory_r2_security.
- **Risk class:** Security-sensitive. [Separate code review](../code-reviews/2026-12-12-phase-c-memory.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0047 through 0049 plus amended 0010, 0023 through 0026, 0030, 0035, 0041, 0042 and 0044](../../../audits/unsafe-log.md).

## 1. Capability correctness

Only the fixed controller can edit. Each operation resolves the exact cap and live AS in the same management domain. Reissue checks stale cap, stale generation, inert root copies, common activation rejection and fresh driver denial. No capability is delegated.

## 2. Trust boundaries

Only constant trusted data and verified high mappings reach the probes. There is no new user input or task-authorized pointer. A direct-map copy holds its real read lease through the last byte. A fresh translation alone provides no ownership.

## 3. Memory safety

Two seven-frame inventories retain every table and leaf. Writes use a single accessor. Software readers complete before the invalidating store. Break completion precedes make. A detached full sweep and retirement precede freeing the tree. A still-mapped page under failed loader rollback remains allocated. No PMM transaction spans peer waits.

## 4. Kernel-mode discipline

Masked high stacks, high fault vectors, local TTBR0 verification, IS-scoped hardware invalidation and per-member synchronization cover their distinct ordering requirements. Real private controls require the same peer barriers before both decisive probes. The final conditional release cannot overwrite abort. A controller that observes abort at cutoff or inside a permit stops without another cause.

## 5. Cryptography

N/A. No new cryptography.

## 6. Secrets and logging

QMP is a trusted development observer of counters and linked code identity. No kernel data or new logging operation is exposed to the EL0 actors. The raw logs remain in the evidence directory.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

Privileged RWX aliases remain a deployment restriction under the [security assessment](../../../architecture/security-model.md#c5-privileged-translation-assessment). Reassess before general mapping services, executable edits, hostile loading, hardware or reuse of ordinary task objects. The QEMU protocol alone cannot qualify those extensions.

## Verdict

**Approve** the corrected T-084 scope. Maintainer integration review remains separate.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c5-shared-translation-completion).
