# Security review 2026-12-12 — C2 core-local ownership

- **Change:** [T-080](../../tasks/phase-c/T-080-establish-per-core-task-ownership.md) under [ADR-0051](../../../decisions/0051-pinned-core-state.md). R1 at `2a4af80` with verification of `4c5f922`. R2 at `f6bbb84` with corrections verified through `e185b02`. The base is `6be306f`.
- **Reviewer:** local_r1_security and fresh local_r2_security.
- **Risk class:** Security-sensitive. [Separate code review](../code-reviews/2026-12-12-phase-c-local.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0038 and 0039 plus revised existing sites](../../../audits/unsafe-log.md).

## 1. Capability correctness

Only the registered owner can lend its table. The empty fallback carries no control authority. Stale and retired registration controls reject before send, delivery or wait. A conflicting live table borrow rejects before IPC. The two real conflict guests instrument the failed claim arm to select the named diagnostic park.

## 2. Trust boundaries

A verified execution identity is a prerequisite even for calls requiring no capability. R1 required both arenas to be checked on equal-root transfers and the physical root to be unique at registration. The real wrong-root controls never ERET. No additional user capability or image trust is granted.

## 3. Memory safety

The live AS remains frozen. All instances enforce the boot seal. Only the selected user root or the permanently reserved empty L0 can serve running tasks. The reviewed sequence excludes outgoing refills and drains local translations before enabling the incoming root. Descriptor changes under concurrent execution remain outside this protocol. R2 tied the raw access proof and changed sites to exact commits and required the full writer inventory. Failed load accounting observes four quarantined table frames in both profiles.

## 4. Kernel-mode discipline

Affinity, one-shot initialization and checked local guards restrict access. No Rust arena borrow or shared lock crosses the raw switch. Cooperative resumptions recover the prior mask in their own context. Terminal transfers abandon the old frame. Peers stay masked and parked with no mutable application access.

## 5. Cryptography

N/A. No new cryptography.

## 6. Secrets and logging

CPU 0 emits the existing diagnostic records for the trusted test board. The new failure markers are confined to disposable source trees. No capability content is emitted.

## 7. Dependencies

N/A. No new dependency.

## 8. Threat-model impact

The retained, fixed-capacity model keeps retired backing live through the end of the boot. It permits neither churn nor migration. Reassess privileged section permissions and stop behavior before peer execution. C2 establishes no asynchronous register safety or remote TLB completion.

## Verdict

**Approve** this corrected C2 ownership scope. Maintainer integration review remains separate.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c2-core-local-ownership).
