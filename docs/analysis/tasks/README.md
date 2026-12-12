# Tasks

Individual task user stories, organized per phase. Each task is a short markdown document following the shape in [`TEMPLATE.md`](TEMPLATE.md).

## Layout

```text
tasks/
├── README.md        — this file
├── TEMPLATE.md      — user-story template
├── phase-a/         — Phase A tasks
│   ├── README.md    — phase-local task index
│   └── T-NNN-<slug>.md
├── phase-b/
├── phase-b2/        — bridge Phase B.2 (dotted phase ID; ADR-0040)
├── phase-c/
└── … (one folder per phase)
```

Task IDs (`T-NNN`) are sequential **across the whole project**, not restarted per phase. The phase folder structure is for reading convenience, not for namespacing IDs.

**Selection · 2026-12-13.** [D1](phase-d/README.md) remains selected. D3 and D7 are the next board drafts. [E0](phase-e/README.md) is the conditional QEMU path. See [current focus](../../roadmap/current.md) and the [selection rules](../../roadmap/execution.md#choose-the-next-experiment).

## Historical checkpoints

**Phase B.2 Track B.2-1 (2026-10-12):** The [approved eight-step sequence](phase-b2/README.md) is merged in [PR #48](https://github.com/HodeTech/Tyrne/pull/48), including optional T-036 and prerequisite T-037. T-030–T-037 are Done with date_done 2026-10-12 and explicit maintainer authorization. Each step has two fresh rounds and verified corrections; first-main CI and default-branch performance dispatch passed. The [post-merge retrospective](../reviews/business-reviews/2026-10-12-phase-b2-track1-completion.md) records completion and remaining scope. Phase B.2 stays Active with 38 tasks remaining; HIGH T-038 is the next Ready candidate, not started.

**Phase B.2 Track B.2-2 (2026-10-16):** Track B.2-2 / T-045–T-056 is Done after maintainer-authorized [PR49](https://github.com/HodeTech/Tyrne/pull/49) merge and verified first-main gates. The [completion retrospective](../reviews/business-reviews/2026-10-16-phase-b2-track2-completion.md) records all twelve delivered tasks, 161 checked criteria, completed evidence-retention maintenance and source-bound validation. Phase B.2 has 20 Done / 19 Ready / 7 Draft tasks; 26 remain unimplemented. HIGH T-038 is next, Ready and unstarted. Track B.2-1 remains Done; Phase B.2 stays Active and continues to gate C/D.

**Phase B.2 completion (2026-12-12).** All 47 tasks are Done. The [merged-source verification](../reports/2026-12-12-pr50-merged-source.md) completes the two earlier checkpoints. [Phase C](phase-c/README.md) followed.

**Phase C completion (2026-12-12).** [PR 51 verification](../reports/2026-12-12-pr51-merged-source.md) closes T-077–T-085. [T-086](phase-d/T-086-decide-pi4-boot-flow.md) is the first Phase D draft. No task is In Progress.

## Status vocabulary

| Status | Meaning |
|--------|---------|
| `Draft` | Exists but criteria are not settled. |
| `Ready` | Criteria settled; dependencies resolved; ready to be picked up. |
| `In Progress` | Actively being worked on. Reflected in [`../../roadmap/current.md`](../../roadmap/current.md). |
| `In Review` | Code / docs landed; awaiting maintainer review. |
| `Done` | Merged and reviewed; acceptance criteria met. |
| `Blocked` | Cannot proceed; reason documented inline. |
| `Superseded` | Replaced; link forward to the replacement(s). |

Status transitions are author-driven. Only the maintainer authorizes `Done`.

## Lifecycle

1. **Create** the task with the [`start-task`](../../../.agents/skills/start-task/SKILL.md) skill. It copies [`TEMPLATE.md`](TEMPLATE.md) into the right phase folder and assigns the next T-NNN.
2. **Move to `In Progress`** when work begins. Update [`../../roadmap/current.md`](../../roadmap/current.md) to point at the task.
3. **Work the acceptance criteria.** Any ADRs listed as dependencies are written (via `write-adr`) before implementation code lands.
4. **Move to `In Review`** when all criteria appear satisfied. The maintainer confirms the work. For a milestone-ending task, prepare the [required closure evidence](../reviews/business-reviews/master-plan.md#acceptance-criteria) before approval. Include the QEMU trace and event count alongside the target results. Verify them against the actual integration source before recording Done.
5. **Move to `Done`** after maintainer-authorized review/merge. Insert the optional `- **date_done:** YYYY-MM-DD` immediately after `Created`, using the real ISO completion date. Omit it while open; do not fabricate historical dates. Update `current.md`; if it was the last task of the milestone, trigger a business review via [`conduct-review`](../../../.agents/skills/conduct-review/SKILL.md).

## Conventions

- Filename: `T-NNN-<kebab-slug>.md`, where `<slug>` is an imperative-verb phrase (`capability-table-foundation`, `el-drop-to-el1`).
- Exactly one task per file.
- Required frontmatter fields are always present — no placeholder values left over from the template. The optional `date_done` follows the lifecycle rule above.
- Acceptance criteria are concrete and testable (3–8 items; at most 10, or split the task).
- If a task has open design decisions, they become ADR acceptance criteria on the task.

See [ADR-0013](../../decisions/0013-roadmap-and-planning.md) for the full planning-process rules.
