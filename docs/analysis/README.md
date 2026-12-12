# Analysis

This folder is **the work**, tracked as it moves through the pipeline. Where [`../roadmap/`](../roadmap/) holds the plan, `analysis/` holds the execution:

- [`tasks/`](tasks/) — individual task user stories, organized per phase.
- [`reviews/`](reviews/) — four event-triggered review types (business, code, security, performance optimization) and on-demand whole-tree master reviews.

The separation is deliberate. The roadmap describes what we *intend*; analysis records what *happens*. The two are cross-linked in both directions but have different readers, different update cadences, and different lifetimes.

See [ADR-0013](../decisions/0013-roadmap-and-planning.md) for the rationale.

## Tasks

Tasks are the unit of work. Each one is a short markdown file following the user-story shape in [`tasks/TEMPLATE.md`](tasks/TEMPLATE.md).

- Tasks live under `tasks/phase-<id>/`. A lettered phase C maps to `phase-c`; the dotted bridge B.2 maps to `phase-b2` and its plan `phase-b2.md`. The phase/milestone or bridge Track is recorded in task metadata.
- Task IDs (`T-NNN`) are sequential across the whole project; they do not restart per phase.
- See [`tasks/README.md`](tasks/README.md) for the index, ID schema, status vocabulary, and lifecycle.

Tasks are created with the [`start-task`](../../.agents/skills/start-task/SKILL.md) skill.

## Reviews

Four event-triggered review types have their own master plans. A fifth family provides on-demand whole-tree master reviews with a distinct run layout.

| Type | Folder | Trigger | Produces |
|------|--------|---------|----------|
| **Business** | [`reviews/business-reviews/`](reviews/business-reviews/) | Milestone completion; maintainer-initiated. | Retrospective covering what landed / what changed / what was learned / what's next. |
| **Code** | [`reviews/code-reviews/`](reviews/code-reviews/) | Per non-trivial change, once PR flow begins. | Quality review (correctness / style / tests / docs) — one file per change. |
| **Security** | [`reviews/security-reviews/`](reviews/security-reviews/) | Per change touching security-sensitive subsystems. | Deep security pass across capability / memory / kernel-discipline / crypto / secrets / dependencies axes. |
| **Performance optimization** | [`reviews/performance-optimization-reviews/`](reviews/performance-optimization-reviews/) | Periodic or on concern. | Hypothesis-driven perf cycle: baseline, hotspot, proposal, measurement, regression check. |
| **Master reviews** | [Master-review README](reviews/master-review/README.md) | On demand, maintainer-initiated whole-tree sweep. | Timestamped run with consolidated report, coverage manifest and per-track evidence. |

The four event-triggered folders contain a `README.md`, a `master-plan.md` and dated canonical reviews. The [master-review family](reviews/master-review/README.md#run-layout) has its own README and timestamped run directories; each consolidated report links its manifest and tracks. Companion plans and nested tracks are discoverable supporting artifacts, not additional canonical verdicts.

The four event-triggered review types use the [`conduct-review`](../../.agents/skills/conduct-review/SKILL.md) skill and their master plans. Whole-tree master reviews follow the [master-review procedure](reviews/master-review/README.md#how-it-is-run).

See [`reviews/README.md`](reviews/README.md) for the cross-cutting review philosophy.

## Cross-links with the roadmap

- A task's frontmatter names the **phase** and **milestone** it belongs to; those are defined in [`../roadmap/phases/`](../roadmap/phases/).
- [`../roadmap/current.md`](../roadmap/current.md) records the selected work and whether a task is active.
- A business review following a milestone closure references the tasks that made up the milestone.
- A code / security / performance review references the specific commit or PR it is assessing.

## Cross-links with decisions

- A task may require an ADR as an acceptance criterion. Link the filed record or the planned purpose in the phase ledger under [ADR-0043](../decisions/0043-documentation-corpus-consistency.md).
- A review may produce new tasks or recommend ADRs; those adjustments are recorded in the review's "Adjustments" section and then executed via the `start-task` / `write-adr` skills.
