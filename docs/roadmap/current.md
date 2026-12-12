# Current focus

The live pointer to selected work, task states and review triggers. Dated banners and earlier live-state/Notes snapshots are preserved in [current-archive.md](current-archive.md); the full plan is in [phases/](phases/).

<!-- current-state:start -->
## Live state — 2026-12-12

- **Active phase:** [D — Raspberry Pi 4](phases/phase-d.md), planning.
- **Selected track:** D1
- **Active task:** None. The first decision is in Draft.
- **Working branch:** development.
- **Last closed phase:** [C — Multi-core](phases/phase-c.md), nine tasks Done after [PR 51 verification](../analysis/reports/2026-12-12-pr51-merged-source.md) and maintainer authorization.
- **Phase inventory:** 2 tasks — 2 Draft; see the [task index](../analysis/tasks/phase-d/README.md).

### Selected task states

| Task | Status |
|------|--------|
| [T-086](../analysis/tasks/phase-d/T-086-decide-pi4-boot-flow.md) | Draft |
| [T-087](../analysis/tasks/phase-d/T-087-scaffold-pi4-bsp.md) | Draft |

### Next work and review triggers

Review the [sequencing proposal](../analysis/reviews/business-reviews/2026-12-13-roadmap-preparation.md) before revising the plan.
Settle the [Pi 4 boot flow](phases/phase-d.md#adr-d1-pi4-boot-flow) before adding the BSP.
Confirm the board revision, firmware and entry assumptions and plan the first physical observations.
Review the proposed decision before acceptance. The next milestone review follows the D1 build and configuration example.
No board implementation has started. [D8](phases/phase-d.md#milestone-d8--qemu-parity-on-pi-4) must cover the full C1–C5 contract on hardware.

### Last reviews

The [Phase C closure review](../analysis/reviews/business-reviews/2026-12-12-phase-c-closure.md) and [independent approval audit](../analysis/reports/2026-12-12-pr51-approval.md) cover the nine completed tasks.
The [prior checkpoint](current-archive.md#phase-c-before-the-pr-51-closure-update) preserves each milestone review.
The [merged-source handoff](../analysis/reports/2026-12-12-pr51-merged-source.md#hardware-handoff) identifies the comparison tree, performance costs and the gates for expanding the fixed workload.
<!-- current-state:end -->

> **Evidence migration (2026-10-16).** Raw evidence links now open the [immutable archive catalog](../analysis/reports/2026-10-16-pr49-evidence-catalog.md). Each link title retains its exact archived member path. Original verdicts, measurements, limitations and execution SHA identities remain historical; the archive bundle restores their original source.
