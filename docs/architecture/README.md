# Architecture documentation

This folder describes **how Tyrne is designed and implemented**. Decisions explain the [why](../decisions/); these chapters explain structure, interactions and data flow. Read coverage and verification separately: an Accepted document can still contain historical or planned material.

## Status

Nine indexed chapters are Accepted. Two planned chapters cover drivers and service composition. [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md) checked all nine existing chapters against the integrated B.2 candidate and updated their freshness markers. Phase B.2 remains active, with Phase C behind its exit gate. See [current focus](../roadmap/current.md).

## Index

The boot, HAL and memory chapters link the [C1 proposal](../decisions/0050-qemu-secondary-start.md) separately from their verified implementation coverage.

The last column records **document editing**, while the middle column records **implementation described**. Previous edit commits were verified at T-045's source baseline and retained in its evidence metadata; the refresh owner is recorded separately below. Covering T-024 or T-028 does not imply those tasks edited the loader chapter.

| Document | Implementation coverage recorded | Status / document edit provenance |
|----------|----------------------------------|-----------------------------------|
| [`overview.md`](overview.md) | B.2 candidate: explicit console feature, public ABI and current-task failure boundary. | Accepted. T-075 candidate verification, with the executable source identified in the chapter. |
| [`security-model.md`](security-model.md) | B.2 candidate: console authority, normal USER backing, current trust and exit limits. | Accepted. T-075 candidate verification, with the executable source identified in the chapter. |
| [`hal.md`](hal.md) | B.2 candidate: typed addresses, unsafe MMU/provider guarantees and EL0 entry. | Accepted. T-075 candidate verification, with the executable source identified in the chapter. |
| [`boot.md`](boot.md) | B.2 candidate: matched userland pipeline, typed boot layout, bounded console and retained root. | Accepted. T-075 candidate verification, with the executable source identified in the chapter. |
| [`scheduler.md`](scheduler.md) | B.2 candidate: FIFO, atomic registration failure, EL0 stack validation and no live slot reuse. | Accepted. T-075 candidate verification, with the executable source identified in the chapter. |
| [`ipc.md`](ipc.md) | B.2 candidate: generation-checked state, leaf transfer, drain before reuse and bare primitives. | Accepted. T-075 candidate verification, with the executable source identified in the chapter. |
| [`exceptions.md`](exceptions.md) | B.2 candidate: offset-checked frames, synchronous FP/SIMD preservation and explicit timer/idle evidence limits. | Accepted. T-075 candidate verification, with the executable source identified in the chapter. |
| [`memory-management.md`](memory-management.md) | B.2 candidate: root-bound flush, conservative recovery, initialized backing and Phase C boundaries. | Accepted. T-075 candidate verification, with the executable source identified in the chapter. |
| [`task-loader.md`](task-loader.md) | B.2 candidate: trusted image backing, typed addresses, per-task context and four smoke variants. | Accepted. T-075 candidate verification, with the executable source identified in the chapter. |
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
