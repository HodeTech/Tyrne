# Current focus

The live pointer to selected work, task states and review triggers. Dated banners and earlier live-state/Notes snapshots are preserved in [current-archive.md](current-archive.md); the full plan is in [phases/](phases/).

<!-- current-state:start -->
## Live state — 2026-12-13

- **Active phase:** [D — Raspberry Pi 4](phases/phase-d.md), planning.
- **Selected track:** D1
- **Active task:** None. The first decision is in Draft.
- **Working branch:** development.
- **Last closed phase:** [C — Multi-core](phases/phase-c.md), nine tasks Done after [PR 51 verification](../analysis/reports/2026-12-12-pr51-merged-source.md) and maintainer authorization.
- **Phase inventory:** 4 tasks — 4 Draft; see the [task index](../analysis/tasks/phase-d/README.md).

### Selected task states

| Task | Status |
|------|--------|
| [T-086](../analysis/tasks/phase-d/T-086-decide-pi4-boot-flow.md) | Draft |
| [T-087](../analysis/tasks/phase-d/T-087-scaffold-pi4-bsp.md) | Draft |

### Next work and review triggers

1. Start with [T-086](../analysis/tasks/phase-d/T-086-decide-pi4-boot-flow.md). Establish a compliant revision, firmware and entry contract. Record which observations need a physical board. Review the proposed boot decision before Acceptance.
2. After T-086 is Done, build the parked ELF and matching configuration under T-087. Review D1 before selecting more work. No Pi implementation or hardware result exists yet.
3. Prefer [D3 and D7](phases/phase-d.md#execution-order) for a repeatable serial cold boot. If hardware or platform compliance blocks progress, follow the [documented selection rules](execution.md#choose-the-next-experiment) for the [E0 drafts](../analysis/tasks/phase-e/README.md). D8 still needs physical A6, B6 and all of C1–C5.

### Last reviews

The [device readiness review](../analysis/reviews/business-reviews/2026-12-13-device-readiness.md) keeps D1 selected. Record the outstanding platform assumptions during the boot review and revisit them at D8.

The [strategic review](../analysis/reviews/business-reviews/2026-12-13-roadmap-preparation.md) and [ADR-0058](../decisions/0058-hardware-and-service-milestones.md) explain the revised order. The [prior D1 snapshot](current-archive.md#d1-before-the-roadmap-revision) preserves the original selection.

The [Phase C closure review](../analysis/reviews/business-reviews/2026-12-12-phase-c-closure.md) and [independent approval audit](../analysis/reports/2026-12-12-pr51-approval.md) cover the nine completed tasks.
The [prior checkpoint](current-archive.md#phase-c-before-the-pr-51-closure-update) preserves each milestone review.
The [merged-source handoff](../analysis/reports/2026-12-12-pr51-merged-source.md#hardware-handoff) identifies the comparison tree, performance costs and the gates for expanding the fixed workload.
<!-- current-state:end -->

> **Evidence migration (2026-10-16).** Raw evidence links now open the [immutable archive catalog](../analysis/reports/2026-10-16-pr49-evidence-catalog.md). Each link title retains its exact archived member path. Original verdicts, measurements, limitations and execution SHA identities remain historical; the archive bundle restores their original source.
