# Architecture documentation

This folder describes **how Tyrne is designed and implemented**. Decisions explain the [why](../decisions/); these chapters explain structure, interactions and data flow. Read coverage and verification separately: an Accepted document can still contain historical or planned material.

## Status

Nine indexed chapters are Accepted. Two planned chapters cover drivers and service composition. [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md) checked all nine existing chapters against the integrated B.2 candidate and updated their freshness markers. Phase B.2 closed on 2026-12-12. [PR 51 verification](../analysis/reports/2026-12-12-pr51-merged-source.md#architecture-and-review-inventory) closed Phase C on QEMU. See [current focus](../roadmap/current.md).

## Index

The nine chapters were rechecked together for [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md) on merged source `c9f97e28c20399f2e90ebbfde4af521801da0604`. The [integration evidence](../analysis/reports/2026-12-12-phase-c-verification.md) and [corrective review](../analysis/reports/2026-12-12-pr51-second-review.md) record the checks and their scope. The only code change after `ff81d4f` was the [host wake test](../analysis/reports/2026-12-12-pr51-second-review.md#arm64-miri-fixture-follow-up). Hardware verification belongs to [D8](../roadmap/phases/phase-d.md#milestone-d8--qemu-parity-on-pi-4).

The last column records **document editing**, while the middle column records **implementation described**. Previous edit commits were verified at T-045's source baseline and retained in its evidence metadata; the refresh owner is recorded separately below. Covering T-024 or T-028 does not imply those tasks edited the loader chapter.

| Document | Implementation coverage recorded | Status / document edit provenance |
|----------|----------------------------------|-----------------------------------|
| [`overview.md`](overview.md) | QEMU mode selection, boot compatibility and actual task execution. | Accepted. T-085 merged-source check and marker update on 2026-12-12. |
| [`security-model.md`](security-model.md) | Fixed workload authority, publication, failure, memory lifetime and deployment gates. | Accepted. T-085 merged-source check and marker update on 2026-12-12. |
| [`hal.md`](hal.md) | Ownership and token scope, local IRQ acknowledgement and directed notification. | Accepted. T-085 merged-source check and marker update on 2026-12-12. |
| [`boot.md`](boot.md) | Guarded entry, PSCI, stack partitions, admission and sealed run handoff. | Accepted. T-085 merged-source check and marker update on 2026-12-12. |
| [`scheduler.md`](scheduler.md) | Cooperative control, pinned rotation, verified identity and idle wake. | Accepted. T-085 merged-source check and marker update on 2026-12-12. |
| [`ipc.md`](ipc.md) | Ordered transfer, wait ownership, receiver retirement and remote notification. | Accepted. T-085 merged-source check and marker update on 2026-12-12. |
| [`exceptions.md`](exceptions.md) | Returning and asynchronous frame layouts, local timer, SGI and stop paths. | Accepted. T-085 merged-source check and marker update on 2026-12-12. |
| [`memory-management.md`](memory-management.md) | Empty-root switch, software drain, hardware completion and isolated reuse. | Accepted. T-085 merged-source check and marker update on 2026-12-12. |
| [`task-loader.md`](task-loader.md) | Pre-admission ownership, image and stack permissions, rollback and quarantine. | Accepted. T-085 merged-source check and marker update on 2026-12-12. |
| `drivers.md` | Planned userspace driver model, grants and IRQ interface. | Planned; no file or edit provenance. |
| `userspace.md` | Planned init, system services and service composition. | Planned; no file or edit provenance. |

T-046 previously rechecked all nine coverage and edit-provenance cells and the overview and boot summary against source. See its [verification report](../analysis/reports/2026-10-13-t046-subsystem-architecture-verification.md). The [T-045 report](../analysis/reports/2026-10-13-t045-architecture-verification.md) retains earlier document-edit provenance and the exact executable/runtime capture. Fresh markers identify source checked, not a later prose commit or maintainer acceptance.

## Reading order

Start with [`overview.md`](overview.md), then [`task-loader.md`](task-loader.md) for the first EL0 path. Follow other chapters for subsystem detail, checking current versus planned boundaries and the source markers. The current security boundary is also summarized in [SECURITY.md](../../SECURITY.md).

## Conventions

- Architectural diagrams use Mermaid, with explanatory prose before each (see [documentation style](../standards/documentation-style.md)).
- Every subsystem document begins with a substantive summary paragraph.
- Code snippets are illustrative pseudocode unless explicitly marked as real source.
- Claims resting on a decision link to its ADR; current implementation claims are checked against executable source and dated riders.
- **Freshness marker:** `> **Last verified against:** YYYY-MM-DD; source <full 40-character commit SHA>; owner <linked T-NNN>.` Use one line per chapter; it names the source baseline checked, not the later document-edit commit. T-045 applies it to overview/loader; T-046 applies it to the other seven chapters.
- Phase closure re-verifies chapters, markers and this index in the closure batch, per the [business review master plan](../analysis/reviews/business-reviews/master-plan.md#acceptance-criteria).
