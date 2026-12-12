# T-076 — Correct v1 boot audit tags and IRQ comments

- **Phase:** B.2
- **Milestone:** Track B.2-5
- **Status:** In Progress
- **Created:** 2026-12-12
- **Author:** Codex (AI agent), under the maintainer's Phase B.2 delegation
- **Dependencies:** [T-069](T-069-unsafe-log-corrections.md), [T-072](T-072-doc-comment-hygiene.md)
- **Informs:** [T-074](T-074-phase-c-readiness-sweep.md), [T-075](T-075-phase-b2-closure.md)
- **ADRs required:** none

## User story

As the maintainer auditing the BSP before Phase C, I want boot storage accesses and IRQ vector comments to use their actual v1 contracts so the concurrency review starts from the correct sources.

## Context

The [Phase C review-derived inventory](../../../roadmap/phases/phase-c.md#review-derived-work-items-2026-07-15-full-repository-review) identifies stale boot publication audit tags and a vector comment that predates B6 EL0 execution. T-069 records the two PL011 constructors and the live bootstrap root accurately. This bounded follow-up corrects the remaining v1 source references while keeping the Phase C synchronization and IRQ design in their existing milestones.

## Acceptance criteria

- [ ] Normal and benchmark BSP `StaticCell` accesses that cite the PL011 constructor tag use UNSAFE-2026-0010 instead. Preserve the legitimate early and persistent UART constructor citations and the separate GIC audit reference.
- [ ] Vector comments describe the active AArch64 EL0 path and the v1 unhandled IRQ slots. State the Phase C routing dependency where relevant.
- [ ] Runtime code and assembly directives remain byte-for-byte identical in source. Verify matching useful load sections for both profiles, prescribed ordinary single-core smoke, and the docs/audit checks.
- [ ] The readiness index names this completed v1 documentation work and preserves the separate C1/C2 synchronization and C3 IRQ gates.

## Out of scope

- Static storage or task ownership refactors.
- IRQ routing or delivery changes, new EL0 behavior, and SMP bring-up.

## Approach

Correct each owner tag against the surrounding operation and append the covered boot coordinates to UNSAFE-2026-0010. The same single-core initialization ordering and exclusive startup lifetime justify both boot modes. Update only the affected assembly comments.

## Definition of done

- [ ] Formatting, kernel Clippy, docs consistency and bidirectional audit checks pass.
- [ ] Ordinary QEMU smoke passes with the expected serial markers and two manually inspected EL0 SVCs.
- [ ] Both independent review rounds and corrections are recorded with T-074. Task and live roadmap record In Review.

## Design notes

This pull-forward consumes two v1 documentation findings from the Phase C review inventory. The original 141 Phase B.2 plan items retain their owners and counts.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Delegated readiness decision | Opened under Track B.2-5. Both prerequisite steps have reviewed evidence under ADR-0045. |
