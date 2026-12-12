# T-077 — Decide the secondary-start contract

- **Phase:** C
- **Milestone:** C1
- **Status:** Done
- **Created:** 2026-12-12
- **date_done:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-074](../phase-b2/T-074-phase-c-readiness-sweep.md), [T-075](../phase-b2/T-075-phase-b2-closure.md)
- **Informs:** [T-078](T-078-establish-bootstrap-ownership.md)
- **ADRs required:** [ADR-C1-secondary-core-start](../../../roadmap/phases/phase-c.md#adr-c1-secondary-core-start) filed as [ADR-0050](../../../decisions/0050-qemu-secondary-start.md), requiring Acceptance before dependent implementation

---

## User story

As the maintainer, I want an architecture-reviewed secondary-start contract on the verified B.2 source, so that the first SMP edit has explicit ownership and evidence prerequisites.

## Context

The B.2 implementation gate passed at `ad62fca`. T-074's recorded baseline predates ADR-0048 and is historical evidence, not the opening comparison for a changed merged tree. The C1 design must resolve the bootstrap ownership dependency without silently implementing the later scheduler.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. [T-075](../phase-b2/T-075-phase-b2-closure.md) records authorized B.2 closure. [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) governs local execution. The maintainer retains final review and completion authority.

## Acceptance criteria

- [x] T-075 records actual merge, first merged-main verification and explicit closure authorization before this task leaves Draft; refresh host, Miri, coverage and ordinary one-core smoke evidence on the exact merged source before C runtime edits. Record source, tool/profile/feature flags and ELF identities; explain differences from T-074.
- [x] File the C1 purpose identity under ADR-0043 and obtain Acceptance before T-078 runtime work. Screen the real low and high bootstrap aliases for the reserved ADR-0034 exposure before CPU_ON. Specify actual QEMU ELF boot path, PSCI version/conduit, physical entry/context, supported topology and configured/present/online identities; distinguish powered OFF from parked WFE.
- [x] The ADR separates full MPIDR affinity, checked dense core index and GIC target identity; defines per-core stack reservation, EL/FP/VBAR/MMU setup, ready publication, timeout, failed/duplicate start and safe parking.
- [x] Inventory every mutable boot/global owner used before rendezvous, including PMM metadata, page tables, diagnostics, panic and perf paths. Assign primary-only, immutable-after-publication, core-local or synchronized access with an IRQ-safe lock/initialization order.
- [x] Document the HAL safety and object-safety implications, required compiler/hardware ordering and transition simulations. Map each C1 criterion to host, linked-ELF or real 1/2/4-core evidence and rejection controls.
- [x] Reconcile the phase ledger, boot/HAL/memory architecture and T-078/T-079 contracts with the Accepted design; record remaining deferred exposures without treating planning choices as implemented.

## Out of scope

Runtime implementation, new interrupt delivery, scheduler dispatch on peers, filing later milestone decisions, or accepting/closing B.2 on the maintainer's behalf.

## Approach

Review the exact merged baseline, cite the applicable Arm/PSCI and QEMU behavior, then compare startup and ownership alternatives in the C1 ADR. Numeric identity is assigned only at filing. T-078 implements the resulting prerequisites before T-079 can call CPU_ON.

## Definition of done

- [x] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [x] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [x] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-01/02/03/10/12. This task owns the opening baseline refresh; later tasks reference it and record only evidence for their actual source changes.

[ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
| 2026-12-12 | Opening comparison | [PR 50 exact merged baseline](../../reports/2026-12-12-pr50-merged-source.md) and [independent verification](../../reports/2026-12-12-pr50-approval.md) complete. The separate QMP observation establishes the startup conditions only. |
| 2026-12-12 | Delegated decision | [Code](../../reviews/code-reviews/2026-12-12-phase-c-start-design.md) reviewed through `349a92e`. Original [security R2](../../reviews/security-reviews/2026-12-12-phase-c-start-design.md) reviewed through `3505247`. The later independent delta recheck through `349a92e` is linked below. Accepted C1 design. Rows 1, 3–5 require T-079 tests and entry audit, row 2 also requires T-078 PMM, storage and table reservation checks. |
| 2026-12-12 | Codex, after maintainer authorization | Done after the [independent approval review](../../reports/2026-12-12-pr51-approval.md) and [PR 51 merge and first-main checks](../../reports/2026-12-12-pr51-merged-source.md) at `c9f97e2`. |

## PR 51 clarification, 2026-12-12

The original design code review reached `349a92e`. The original security R2 reached `3505247`. The [dated independent recheck](../../reports/2026-12-12-phase-c-checklist.md) covers the remaining six-file delta through `349a92e`.
