# T-077 — Decide the secondary-start contract

- **Phase:** C
- **Milestone:** C1
- **Status:** Draft
- **Created:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-074](../phase-b2/T-074-phase-c-readiness-sweep.md), [T-075](../phase-b2/T-075-phase-b2-closure.md)
- **Informs:** [T-078](T-078-establish-bootstrap-ownership.md)
- **ADRs required:** [ADR-C1-secondary-core-start](../../../roadmap/phases/phase-c.md#adr-c1-secondary-core-start) (stable planned identity; file and obtain Acceptance before dependent implementation)

---

## User story

As the maintainer, I want an architecture-reviewed secondary-start contract on the verified B.2 source, so that the first SMP edit has explicit ownership and evidence prerequisites.

## Context

B.2 permits planning drafts but remains a whole-phase implementation gate. T-074's recorded baseline predates ADR-0048 and is historical evidence, not the opening comparison for a changed merged tree. The C1 design must resolve the bootstrap ownership dependency without silently implementing the later scheduler.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. This is a planning draft: [ADR-0040](../../../decisions/0040-phase-b2-consolidation-bridge.md) keeps C gated until T-075's authorized closure. After B.2, ordinary dependency completion applies unless [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) is Accepted. ADR-0045 covers B.2 only.

## Acceptance criteria

- [ ] T-075 records actual merge, first merged-main verification and explicit closure authorization before this task leaves Draft; refresh host, Miri, coverage and ordinary one-core smoke evidence on the exact merged source before C runtime edits. Record source, tool/profile/feature flags and ELF identities; explain differences from T-074.
- [ ] File the C1 purpose identity under ADR-0043 and obtain Acceptance before T-078 runtime work. Screen the real low and high bootstrap aliases for the reserved ADR-0034 exposure before CPU_ON. Specify actual QEMU ELF boot path, PSCI version/conduit, physical entry/context, supported topology and configured/present/online identities; distinguish powered OFF from parked WFE.
- [ ] The ADR separates full MPIDR affinity, checked dense core index and GIC target identity; defines per-core stack reservation, EL/FP/VBAR/MMU setup, ready publication, timeout, failed/duplicate start and safe parking.
- [ ] Inventory every mutable boot/global owner used before rendezvous, including PMM metadata, page tables, diagnostics, panic and perf paths. Assign primary-only, immutable-after-publication, core-local or synchronized access with an IRQ-safe lock/initialization order.
- [ ] Document the HAL safety and object-safety implications, required compiler/hardware ordering and transition simulations. Map each C1 criterion to host, linked-ELF or real 1/2/4-core evidence and rejection controls.
- [ ] Reconcile the phase ledger, boot/HAL/memory architecture and T-078/T-079 contracts with the Accepted design; record remaining deferred exposures without treating planning choices as implemented.

## Out of scope

Runtime implementation, new interrupt delivery, scheduler dispatch on peers, filing later milestone decisions, or accepting/closing B.2 on the maintainer's behalf.

## Approach

Review the exact merged baseline, cite the applicable Arm/PSCI and QEMU behavior, then compare startup and ownership alternatives in the C1 ADR. Numeric identity is assigned only at filing. T-078 implements the resulting prerequisites before T-079 can call CPU_ON.

## Definition of done

- [ ] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [ ] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [ ] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-01/02/03/10/12. This task owns the opening baseline refresh; later tasks reference it and record only evidence for their actual source changes.

No numeric ADR is reserved by this draft. [ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
