# Current focus

The live pointer to selected work, task states and review triggers. Dated banners and earlier live-state/Notes snapshots are preserved in [current-archive.md](current-archive.md); the full plan is in [phases/](phases/).

<!-- current-state:start -->
## Live state — 2026-12-12

- **Active phase:** [C — Multi-core](phases/phase-c.md).
- **Selected track:** C5
- **Active task:** None. All selected work awaits review or assignment.
- **Working branch:** development.
- **Last closed phase:** [B.2](phases/phase-b2.md), 47 tasks Done after [merged-source verification](../analysis/reports/2026-12-12-pr50-merged-source.md) and explicit authorization.
- **Phase inventory:** 9 tasks — 9 In Review; see the [task index](../analysis/tasks/phase-c/README.md).

### Selected task states

| Task | Status |
|------|--------|
| [T-084](../analysis/tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) | In Review |
| [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md) | In Review |

### Next work and review triggers

Follow [ADR-0049](../decisions/0049-phase-c-reviewed-delivery.md) for local execution. C1–C5 passed local milestone review. The [T-085 integration packet](../analysis/reports/2026-12-12-phase-c-verification.md) records the candidate for review. Maintainer review, merge, first-main verification and explicit completion authorization remain open. Observe the [exposure gates](phases/phase-c.md#execution-order-and-exposure-gates) and the [readiness inventory](phases/phase-c.md#phase-c-readiness-index).

### Last reviews

[PR 51 second review](../analysis/reports/2026-12-12-pr51-second-review.md) covers the updated executable, [ADR-0057](../decisions/0057-phase-c-isolated-owner.md), the independent rounds and the two scoped T-085 decisions. The maintainer review and closure gates remain open.

T-085 completed both local [code and evidence](../analysis/reviews/code-reviews/2026-12-12-phase-c-integration.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-c-integration.md) rounds. See the [phase summary](../analysis/reviews/business-reviews/2026-12-12-phase-c-integration.md) and [performance review](../analysis/reviews/performance-optimization-reviews/2026-12-12-phase-c-integration.md).

[C5 milestone](../analysis/reviews/business-reviews/2026-12-12-phase-c5.md), [implementation and evidence](../analysis/reviews/code-reviews/2026-12-12-phase-c-memory.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-c-memory.md) cover T-084.

[C4 milestone](../analysis/reviews/business-reviews/2026-12-12-phase-c4.md), [implementation and evidence](../analysis/reviews/code-reviews/2026-12-12-phase-c-remote.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-c-remote.md) cover T-083.

[C3 milestone](../analysis/reviews/business-reviews/2026-12-12-phase-c3.md), [implementation and evidence](../analysis/reviews/code-reviews/2026-12-12-phase-c-preempt.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-c-preempt.md) cover T-081 and T-082.

C3 [interrupt qualification](../analysis/reviews/code-reviews/2026-12-12-phase-c-irq.md) and [security review](../analysis/reviews/security-reviews/2026-12-12-phase-c-irq.md) verify T-081 through `e89fba5`.

C3 [design](../analysis/reviews/code-reviews/2026-12-12-phase-c-scheduler-design.md) and [independent security](../analysis/reviews/security-reviews/2026-12-12-phase-c-scheduler-design.md) reviews cover the interrupt and scheduling contract.

[C2 milestone](../analysis/reviews/business-reviews/2026-12-12-phase-c2.md), [implementation and evidence](../analysis/reviews/code-reviews/2026-12-12-phase-c-local.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-c-local.md) cover T-080.

[C1 milestone](../analysis/reviews/business-reviews/2026-12-12-phase-c1.md), [startup and evidence](../analysis/reviews/code-reviews/2026-12-12-phase-c-startup.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-c-startup.md) cover T-079.

[Bootstrap ownership and evidence](../analysis/reviews/code-reviews/2026-12-12-phase-c-ownership.md) and [independent security](../analysis/reviews/security-reviews/2026-12-12-phase-c-ownership.md) approve the T-078 corrections.

C1 [design](../analysis/reviews/code-reviews/2026-12-12-phase-c-start-design.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-c-start-design.md) reviews approve the corrected proposal.

[Preparation](../analysis/reviews/code-reviews/2026-12-12-phase-c-preparation.md) and [B.2 independent audit](../analysis/reports/2026-12-12-pr50-approval.md).

### Notes

The C candidate at `35bd4e6` has 49 [audit entries](../audits/unsafe-log.md), 48 Active and one Removed. B.2 closed with 34 entries.
<!-- current-state:end -->

> **Evidence migration (2026-10-16).** Raw evidence links now open the [immutable archive catalog](../analysis/reports/2026-10-16-pr49-evidence-catalog.md). Each link title retains its exact archived member path. Original verdicts, measurements, limitations and execution SHA identities remain historical; the archive bundle restores their original source.
