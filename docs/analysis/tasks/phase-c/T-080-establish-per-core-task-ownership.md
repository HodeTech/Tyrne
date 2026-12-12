# T-080 — Establish per-core task ownership

- **Phase:** C
- **Milestone:** C2
- **Status:** Done
- **Created:** 2026-12-12
- **date_done:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-079](T-079-start-secondary-cores.md)
- **Informs:** [T-081](T-081-verify-asynchronous-interrupt-context.md)
- **ADRs required:** [ADR-C2-per-core-state](../../../roadmap/phases/phase-c.md#adr-c2-per-core-state) filed as [ADR-0051](../../../decisions/0051-pinned-core-state.md), requiring Acceptance before dependent implementation

---

## User story

As the scheduler and syscall paths, I want explicit core-local and shared-object ownership, so that each operation retains a valid caller and cannot alias another core's exclusive state.

## Context

C1 peers only rendezvous. Exposing task, capability, IPC or address-space state requires a stronger contract. Reading a caller tuple once cannot keep its generation, table and backing alive, and local IRQ masking does not exclude another core.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. [T-075](../phase-b2/T-075-phase-b2-closure.md) records authorized B.2 closure. [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) governs local execution. The maintainer retains final review and completion authority.

## Acceptance criteria

- [x] File and obtain Acceptance for the C2 ADR before implementation: per-core lookup, ownership/access lifetime, shared synchronization, lock order and membership rules. Assign every ordinary, exception, syscall, perf and panic static/raw-pointer consumer an enforced disposition.
- [x] Implement checked core-local current/idle/context/IRQ/timer access and core/execution-context-affine mask guards. Test invalid indices, marker isolation, nesting, first dispatch and exit paths whose old guard frames are never resumed. Distinguish the suspended cooperative mask token from shared guards. Verify compiler ordering at mask, restoration and sleep boundaries.
- [x] Maintain a stable Task identity/generation/table/window/live-AS registration binding through use. Registration, lookup and retirement exclude duplicate owners; stale/incomplete binding fails closed. Account for fallback storage and the actual TTBR0 on user, kernel and idle transitions. Host/Miri and guest tests exercise their respective boundaries.
- [x] Implement compatible PMM, capability-table, object-arena, IPC and AS/loader transaction access rules. No conflicting shared borrow or guard survives a switch or IRQ reentry; reusable concurrent host tests include coupled preflight/commit failures.
- [x] Review the local root/ASID-0 activation protocol against architecture sources and linked code before concurrent dispatch, separately from descriptor break-before-make. Enforce an interim immutable/exclusively core-owned AS/backing policy until T-084; audit every map/unmap/copy/loader entry point against it.
- [x] Record and obtain the required lifecycle decision before reuse/churn: enforce retained bounded no-reuse or implement complete terminal-state, queue/wait drain, registration retirement and reclamation. Decide ADR-0034 exposure and the interim K3-4/panic stop scope; implement earlier safeguards if this workload crosses their triggers.
- [x] Record per-core guest and one-core regression evidence, reconcile scheduler/memory/security architecture and unsafe contracts, and complete C2 review before newly exercised IRQs in T-081.

## Out of scope

Preemption, actual timer IRQ delivery, cross-core IPC, live shared-AS mutation/reclamation, arbitrary image loading or full Phase E supervision.

## Approach

Extend the C1 foundation according to an Accepted per-core/ownership ADR. Resolve lifecycle and section-permission triggers explicitly, using a separate filed decision if the alternatives exceed the C2 contract. Verify local MMU switching now rather than waiting for C5 to make concurrent dispatch safe.

## Definition of done

- [x] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [x] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` and affected userland clippy pass; host tests and the task-specific guest/Miri checks pass.
- [x] Any unsafe/assembly change follows [unsafe-policy.md](../../../standards/unsafe-policy.md), updates the [audit log](../../../audits/unsafe-log.md), and completes ordinary and separate security review before dependency completion.
- [x] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [x] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-01/04/05/08/09/11. A retained-allocation decision must enforce no slot/backing reuse and bounded capacity. It does not claim full teardown or silently change the accepted finite-generation window.

No numeric ADR is reserved by this draft. [ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
| 2026-12-12 | Codex | ADR-0051 simulation mapping in row order. 1. Local bank tests and guest markers. 2. Duplicate registration and rollback controls. 3. TTBR switch audit and guest SVC. 4. Stale binding and fallback tests. 5. Retirement tests and exit audit. |
| 2026-12-12 | Independent design reviewers | [Code](../../reviews/code-reviews/2026-12-12-phase-c-local-design.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-local-design.md) reviewed ADR-0051 in two rounds. Implementation gates remain open. |
| 2026-12-12 | Codex and two independent rounds | [Implementation, evidence and corrections](../../reviews/code-reviews/2026-12-12-phase-c-local.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-local.md). In Review pending maintainer integration. |
| 2026-12-12 | Codex, after maintainer authorization | Done after the [independent approval review](../../reports/2026-12-12-pr51-approval.md) and [PR 51 merge and first-main checks](../../reports/2026-12-12-pr51-merged-source.md) at `c9f97e2`. |

## PR 51 clarification, 2026-12-12

The [dated trailer mapping](../../reports/2026-12-12-pr51-recheck.md#historical-trailers) preserves C2 ADR and audit attribution without rewriting history.
