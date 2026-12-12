# 0049 — Reviewed delivery of Phase C on development

- **Status:** Accepted
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C decisions delegated to Codex)

## Context

The maintainer requested a single Phase C series on `development`, two independent review rounds per step and one subsequent PR for personal review.
The ordinary [dependency rule](../analysis/tasks/README.md#lifecycle) waits for Done and the [previous exception](0045-phase-b2-reviewed-delivery.md) is limited to B.2.
Waiting for a separate merge at each dependency would prevent the requested sequence.
Technical decision authority does not authorize publishing, merging or recording a human review.

## Decision drivers

- A deployed change in interrupt or memory ownership can invalidate earlier evidence.
- Secondary startup, asynchronous state and remote completion each need a verified predecessor.
- Preserve the maintainer's final approval and the existing B.2 exit bar.

## Considered options

1. Merge every prerequisite independently.
2. Admit a reviewed local predecessor for this delivery only.
3. Review all changes together after integration.

## Decision outcome

Choose option 2, effective only after [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md) is Done and this record is Accepted.
The maintainer's 2026-12-12 instruction authorizes local commits followed by independent reviews, including sensitive changes, with personal review at the final PR.
This sequencing exception to [commit style](../standards/commit-style.md#ai-authored-commits) covers Phase C only.
No new dependency is authorized.
It preserves the [unsafe policy](../standards/unsafe-policy.md), a separate security verdict, all five milestone decisions and final human approval.

1. Recheck the source and acceptance criteria. Propose each design, review it independently, re-read and correct it, then record Acceptance separately before dependent implementation. Keep its simulations tied to tests and audit entries.
2. Check and commit one coherent step at a time. Run two code review rounds on every step, using fresh independent agents in each round. For sensitive changes, also run a separate security review with a fresh independent agent in each round. Reproduce and fix confirmed findings, commit corrections, then use new reviewers for the cumulative second round. Verify corrections on the resulting commits. Record approvals and trailers on the corresponding review commit where the reviewer was unknown at implementation time. Never backdate approval.
3. Start the next dependency only with a committed predecessor, passing applicable gates, both rounds, any due milestone review and no unresolved confirmed finding. A prerequisite may remain In Review. Reopen affected gates after material changes. Keep transient failures, limitations and host-only evidence explicit.
4. Do not mark Phase C Done or Closed before maintainer review, actual merge, first-main verification and explicit completion authorization. No change to repository settings, publication or merge follows from this record.

### Simulation

Not applicable. This decision governs delivery.

### Dependency chain

The [task index](../analysis/tasks/phase-c/README.md) identifies the nine existing contracts. After T-075 the order is:

1. [T-077](../analysis/tasks/phase-c/T-077-decide-secondary-start-contract.md) decides C1 and records the exact baseline.
2. [T-078](../analysis/tasks/phase-c/T-078-establish-bootstrap-ownership.md) proves bootstrap ownership before [T-079](../analysis/tasks/phase-c/T-079-start-secondary-cores.md) starts peers.
3. [T-080](../analysis/tasks/phase-c/T-080-establish-per-core-task-ownership.md) establishes C2 ownership.
4. [T-081](../analysis/tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) verifies interrupts before [T-082](../analysis/tasks/phase-c/T-082-enable-preemptive-scheduling.md) enables preemption.
5. [T-083](../analysis/tasks/phase-c/T-083-implement-cross-core-ipc.md) verifies C4 IPC, then [T-084](../analysis/tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) verifies C5 memory completion.
6. [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md) owns integrated evidence and closure.

## Consequences

### Positive

Each increase in concurrency has a reviewable predecessor on the requested branch.

### Negative

One PR has a larger review surface. Retain a per-step commit map and rerun affected checks on the combined source.
Local commits may precede human inspection. The maintainer can reject any part before integration.

### Neutral

The five purpose identities and the C/D hardware handoff remain unchanged. No other phase inherits this exception.

## Pros and cons of the options

### Option 1

- Pro — Each prerequisite has a merged baseline.
- Con — Requires repeated PRs and human intervention during the dependency chain.

### Option 2

- Pro — Review evidence accumulates before each new exposure.
- Con — Later changes can invalidate earlier results and require another pass.

### Option 3

- Pro — One integration review has the complete diff.
- Con — A mistaken ownership contract could spread to every subsequent layer before review.

## References

- [Phase C exposure gates](../roadmap/phases/phase-c.md#execution-order-and-exposure-gates)
- [B.2 exit bar](0040-phase-b2-consolidation-bridge.md)
- [Evidence retention](0044-review-evidence-retention.md)

## Delivery record for PR 51, 2026-12-12

The [first corrective review](../analysis/reports/2026-12-12-pr51-recheck.md) records an ordering deviation for ADR-0055 and ADR-0056. Their later acceptance governs the reviewed behavior going forward. It cannot establish prior approval. The deviations remain in the historical record. All subsequent design changes require an independently reviewed proposal and separate acceptance before dependent implementation. This rider grants no standing exception, closure or merge authority.
