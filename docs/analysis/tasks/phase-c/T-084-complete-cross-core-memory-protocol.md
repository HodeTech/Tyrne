# T-084 — Complete the cross-core memory protocol

- **Phase:** C
- **Milestone:** C5
- **Status:** Done
- **Created:** 2026-12-12
- **date_done:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-083](T-083-implement-cross-core-ipc.md)
- **Informs:** [T-085](T-085-verify-phase-c-integration.md)
- **ADRs required:** [ADR-C5-tlb-shootdown](../../../roadmap/phases/phase-c.md#adr-c5-tlb-shootdown) filed as [ADR-0054](../../../decisions/0054-shared-translation-completion.md), requiring Acceptance before dependent implementation

---

## User story

As address-space owners, we want mapping changes to complete across affected cores before backing reuse, so that stale translations and in-flight direct-map accesses cannot observe another owner's frames.

## Context

Earlier milestones enforce a restricted AS/backing policy. C5 must provide a full cross-core protocol even if those workloads never mutate a shared live AS. Hardware broadcast versus IPI, ASIDs and lock topology remain design choices; invalidating a TLB alone does not terminate an already executing copy.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. [T-075](../phase-b2/T-075-phase-b2-closure.md) records authorized B.2 closure. [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) governs local execution. The maintainer retains final review and completion authority.

## Acceptance criteria

- [x] File and obtain Acceptance for the C5 ADR before implementation: active-AS membership/entry races, mutation and walker exclusion, compiler/architectural ordering, completion, failure and frame/root lifetime. Distinguish root switching from descriptor break-before-make; justify local versus broadcast scope and any ASID policy.
- [x] Implement the selected protocol for cap_map/cap_unmap, loader/AS rollback, table walkers, user probes/copies and direct-map backing. Hold ownership/pins or a verified grace period through every access and reclaim only after both access lifetime and invalidation completion.
- [x] A core entering/leaving an AS cannot escape a concurrent invalidation. Delayed or missing completion prevents unsafe reuse and produces the selected bounded fail-closed outcome without deadlocking on a conflicting lock.
- [x] Preserve MapperFlush root identity and cover all token consumers: single/bulk flush, ignored batch, mismatch/rootless conservative recovery and any ASID/generation reuse. Avoid gratuitous broadcast on unrelated local activations; document the scope each consumer discharges.
- [x] Host/Miri interleavings and actual 2/4-core guests cover stale translation, permission change, task-entry race, delayed acknowledgement and frame/root reuse, including in-flight copies. Exercise reclamation of isolated roots and frames separately from any retained task slots. Negative controls establish that the test detects stale/reused backing rather than only printing an acknowledgement.
- [x] Record one-core and applicable profile/feature regression evidence and reconcile memory/HAL/security architecture, audit entries and enforced restriction removal. Complete C5 milestone review before T-085 integration.

## Out of scope

Assuming IS-suffixed TLBI is free, treating a leaf recheck as lifetime protection, mandatory ASIDs, removing unrelated exposure restrictions or Pi hardware verification.

## Approach

Specify completion and ownership before selecting transport. Review architecture citations and emitted instruction sequences; use tests that delay entry/acknowledgement and backing reuse to exercise the exact race. Relax each interim restriction only when its replacement is verified.

## Definition of done

- [x] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [x] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` and affected userland clippy pass; host tests and the task-specific guest/Miri checks pass.
- [x] Any unsafe/assembly change follows [unsafe-policy.md](../../../standards/unsafe-policy.md), updates the [audit log](../../../audits/unsafe-log.md), and completes ordinary and separate security review before dependency completion.
- [x] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [x] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-04/05/08/10/11. Completion is a protocol boundary, not a promise to interrupt an arbitrary already-running peer before its next memory instruction.

The proposal is filed as [ADR-0054](../../../decisions/0054-shared-translation-completion.md). [ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
| 2026-12-12 | Codex | ADR-0054 simulation mapping in row order. 1 → host access-drain interleavings and real two-pass copy hold. 2 → late-entry and leaving-owner guest, stale generation host controls. 3 → actual low reads, user AT permission probes and retained-wrong-value negative. 4 → host flush recovery and real delayed and withheld acknowledgement. 5 → PMM reuse and stale handle rejection. Cover existing UNSAFE-2026-0023 through 0026, 0030, 0041 and planned shared lifecycle and maintenance entries. |
| 2026-12-12 | Independent design reviewers | [Code](../../reviews/code-reviews/2026-12-12-phase-c-memory-design.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-memory-design.md) reviewed ADR-0054 in two rounds. Implementation gates remain open. |
| 2026-12-12 | Codex and two independent rounds | [Implementation, evidence and corrections](../../reviews/code-reviews/2026-12-12-phase-c-memory.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-memory.md). In Review pending maintainer integration. |
| 2026-12-12 | Codex, planned verification | [ADR-0057](../../../decisions/0057-phase-c-isolated-owner.md) rows 1–2 → forced weak outcomes, second claim after drop and linked debug/release claim bounds. Row 3 → zero generation and live duplicate rejection. Row 4 → wrong identity, live leaves and failed completion preserve the registration. Row 5 → same-root reuse and stale tag rejection. Real detach, final sweep and post-guard PMM handling use UNSAFE-2026-0047 and UNSAFE-2026-0049 plus the memory guest matrix. |
| 2026-12-12 | Codex, ADR-0057 verification | At `ff81d4f`, rows 1–2 passed in `claim_has_a_finite_exclusive_budget` and `production_claim_survives_drop` plus the four linked C5 images. Row 3 passed the zero-generation, duplicate-root and populated-candidate controls. Row 4 passed `isolated_generation_and_retirement_require_driver_completion` and the live-leaf and cross-domain rejections. Row 5 passed `isolated_same_root_reuse_and_partial_batches` and the [guest matrix](../../reports/2026-12-12-pr51-second-review.md). |
| 2026-12-12 | Codex, after maintainer authorization | Done after the [independent approval review](../../reports/2026-12-12-pr51-approval.md) and [PR 51 merge and first-main checks](../../reports/2026-12-12-pr51-merged-source.md) at `c9f97e2`. |
