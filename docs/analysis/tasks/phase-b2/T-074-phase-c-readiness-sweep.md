# T-074 — Run the Phase C readiness sweep

- **Phase:** B.2
- **Milestone:** Track B.2 readiness (exit-gating: [T-075](T-075-phase-b2-closure.md) depends on it; consumes Polish items)
- **Status:** Done
- **Created:** 2026-10-11
- **date_done:** 2026-12-12
- **Author:** Claude (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-033](T-033-qemu-tooling-smp-and-timeout.md), [T-034](T-034-ci-qemu-smoke-job.md), [T-047](T-047-roadmap-state-and-phase-index-sync.md), [T-054](T-054-adr-ledger-renumbering-cascade.md)
- **Informs:** [T-075](T-075-phase-b2-closure.md), [T-077](../phase-c/T-077-decide-secondary-start-contract.md)
- **ADRs required:** none (a successor ADR or rider only if the single-core-marker decision below needs one)

---

## User story

As the maintainer about to open Phase C, I want every SMP-readiness item scattered across the roadmap folded into one index and into the C1–C5 milestone plans, so that Phase C starts on the day Phase B.2 closes without rediscovering its entry gates.

## Context

Opened under [ADR-0040](../../../decisions/0040-phase-b2-consolidation-bridge.md), which allows Phase C *planning* while B.2 is open but forbids opening Phase C milestones or leaving `Draft` on Phase C tasks. The Polish list in [`phase-b2.md`](../../../roadmap/phases/phase-b2.md) asks for a consolidated Phase C readiness index and a cross-reference table "before Phase C tasks are scoped", and for the single-core assumption to become one greppable marker. Separately, [`phase-c.md`](../../../roadmap/phases/phase-c.md) §"Review-derived work items" records items that none of the milestone bodies C1–C5 mentions yet: cross-core `Pmm` serialization as a boot-order gate on `CPU_ON` (C1/C2), the `ipc_send` `unreachable!()` (C3), the `user_access.rs` interleaving invariant, cross-core panic propagation (C4), and the two SMP-critical entry gates (`StaticCell`'s blanket `Sync`, the non-atomic PMM bitmap) which remain **Phase C** work and are not fixed in B.2. The task runs late in B.2 so it can use the final ADR numbers ([T-054](T-054-adr-ledger-renumbering-cascade.md)), the carry-forwards added by [T-047](T-047-roadmap-state-and-phase-index-sync.md), and the working smoke job and `--smp N` tooling ([T-034](T-034-ci-qemu-smoke-job.md), [T-033](T-033-qemu-tooling-smp-and-timeout.md)).

## Acceptance criteria

- [x] `phase-c.md` gains one readiness index (a table: item → origin → milestone it gates → owner task/ADR → state) that lists the two entry gates, the review-derived items of its §§1–4, the Phase B carry-forwards (object-lifecycle ADR, ADR-0034, K3-4, the three seam-review flags added by T-047) and the B.2 outputs Phase C depends on (smoke job, `--smp N`, `without_interrupts` prerequisites).
- [x] Each review-derived item is folded into the milestone C1–C5 sub-breakdown or acceptance criteria that it gates, with the wording of the original item preserved by link, not duplicated; in particular C1 names the cross-core `Pmm` serialization as a boot-order gate on `CPU_ON`, and C4 names cross-core panic propagation.
- [x] Every item is classified **stays in Phase C** or **pulled forward into a Phase B.2 task**. For any pulled-forward item (for example the `ipc_send` `unreachable!()` that `phase-c.md` calls "cheap to defuse now") a new `T-NNN` is opened under `docs/analysis/tasks/phase-b2/` with the next free number and added to the [task index](README.md) and to the Dependencies of [T-075](T-075-phase-b2-closure.md) in the same change.
- [x] The Phase C ADR ledger uses the numbers/identifiers produced by T-054, and each of C1–C5's ADRs is mapped to its milestone once.
- [x] **Decisions recorded** in this task's review history: (a) whether the "single-core v1" assumption becomes one greppable marker (constant or `cfg` feature) referenced by the roughly 13 subsystems that rely on it, and (b) whether a second whole-tree master review is run at the B→C boundary (run now, or explicitly skipped with the reason). If (a) is "yes" the marker is added or a Phase C task is opened for it.
- [x] A Phase-C-opening baseline is recorded (host tests, Miri, coverage, smoke trace with `--smp 1`), giving the before/after line the Polish item asks for.
- [x] Verification: every link in the touched files resolves; `git diff --stat` shows only roadmap/task files unless a pulled-forward task is implemented separately.

## Out of scope

- Fixing `StaticCell` or making the PMM bitmap atomic or serialised — these are Phase C Milestone C1/C2 entry gates.
- Opening Phase C milestones or moving any Phase C task past `Draft` (forbidden while B.2 is open by ADR-0040).
- Writing the Phase C ADRs.

## Approach

Read `phase-c.md` §§1–4 and "Polish & excellence (SMP prep)" in full, then build the index table first and fold each row into the milestone text, linking back to the original item. Keep the reasoning for each classification in one line. Run the sweep late. The index, folding and classification (criteria 1-5) need only the four dependencies; the baseline of criterion 6 must be taken on the post-B.2 tree, that is after the Track B.2-1 and B.2-3 code tasks have landed, and the commit it was taken at is recorded.

## Definition of done

- [x] Every relative link in each touched file resolves.
- [x] Any new task file follows [`TEMPLATE.md`](../TEMPLATE.md) and the [`start-task`](../../../../.agents/skills/start-task/SKILL.md) rules and is indexed.
- [x] Commit message follows [`commit-style.md`](../../../standards/commit-style.md) (scope `roadmap`).
- [x] Task status updated to `In Review`; [`current.md`](../../../roadmap/current.md) updated.

## Design notes

- **Open decisions:** single-core marker (criterion 5a); second master review (criterion 5b).
- The Polish items this task consumes are in `phase-b2.md` §"Polish & excellence opportunities" (Documentation: "Consolidate the scattered Phase-C readiness backlog"; "Add a Phase-C readiness sweep cross-reference table"; Cross-cut concurrency/SMP: the `TYRNE_SINGLE_CORE_V1` marker; Documentation: "Run a second whole-tree master review at the Phase B → Phase C boundary").
- The readiness scope is settled. The two v1 documentation corrections travel with the sweep under T-076.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-10-11 | Claude (AI agent) | opened under ADR-0040; status Draft |
| 2026-12-12 | Delegated readiness decision | Keep Phase C runtime work in C. Pull forward only the two v1 source-documentation findings as [T-076](T-076-v1-boot-audit-and-irq-comments.md), under the existing B.2-5 track. No single-core feature switch or constant. Use the readiness index as the cross-subsystem inventory. Do not run a second whole-tree master review. The current independent review rounds, readiness sweep and final consolidated gates recheck the changed source and the interfaces that Phase C will inherit. |
| 2026-12-12 | Independent code and security reviewers | [Both code rounds](../../reviews/code-reviews/2026-12-12-phase-b2-step11.md) and [both security rounds](../../reviews/security-reviews/2026-12-12-phase-b2-step11.md) complete through `f8e8abb`. |

The single-core mode marker would describe a build choice without enforcing synchronization, lifetime or core-local IRQ ownership. C1/C2 must establish those contracts at each owner. The IPC commit arm remains with C3 because returning a typed error after accepting a transfer requires a coordinated state and ownership rollback or serialization. The v1 path has exclusive, noninterleaved execution. Both entry gates remain prerequisites to bringing a secondary core online.

### One-core opening baseline

This baseline is from frozen `eea7369d21dafd11bd592d75f5c1867952f730d3` on native Apple Silicon ARM64, Rust nightly pinned to 2026-01-15, QEMU 11.1.1 TCG and local cargo-llvm-cov 0.9.0. The hosted coverage recipe currently pins cargo-llvm-cov 0.6.16. Retain this historical source and its results. [T-077](../phase-c/T-077-decide-secondary-start-contract.md) must refresh the comparison on the actual verified B.2 merge before C runtime edits; this baseline predates ADR-0048.

| Verification | Result |
|---|---|
| `cargo host-test` | 395 unit tests and five doctests pass. Two pre-existing doctests are ignored. |
| `cargo miri test --workspace --exclude tyrne-bsp-qemu-virt --features tyrne-kernel/debug-console` | 413 unit tests and five doctests pass. Miri retains its existing exposed-provenance warning. |
| `cargo llvm-cov --workspace --features tyrne-kernel/debug-console --exclude tyrne-bsp-qemu-virt --exclude tyrne-user --exclude tyrne-userland-hello --summary-only` | 97.11% regions (465 of 16,095 missed), 95.07% functions (43 of 872 missed) and 96.70% lines (310 of 9,393 missed). |
| `tools/smoke.sh --smp 1 --int` | Four profile and feature combinations pass. Every run records two EL0-to-EL1 SVCs, the exit and completion markers in order, and zero other fault classes. Only the enabled feature emits the greeting. |

The [readiness index](../../../roadmap/phases/phase-c.md#phase-c-readiness-index) maps all 46 review observations, seven Phase B carry-forwards and five B.2 prerequisites. Each original observation is linked separately. C1 through C5 link the index from their own requirements, and each planned ADR has one purpose identity and one owning milestone under T-054. The run used one core and gives baseline evidence for the current flags and build pipeline. C1 owns the first secondary-core runtime evidence.


### Recorded smoke excerpt

Each run supplied its explicitly built, matching ELF to smoke. Compile userland in the same profile before its BSP, and pass `--features debug-console` when building the enabled BSP. The following are the recorded 1-based line numbers in the PID-suffixed raw logs.

| Invocation flags for `tools/smoke.sh` | CPU 0 SVC markers | EL0-to-EL1 entry lines | Greeting | Task exit | Completion |
|---|---:|---:|---:|---:|---:|
| `--smp 1 --int --timeout 3` | 11, 18 | 12, 19 | — | 24 | 27 |
| `--smp 1 --int --timeout 3 --debug-console` | 11, 19 | 12, 20 | 17 | 25 | 28 |
| `--smp 1 --int --timeout 3 --release` | 11, 18 | 12, 19 | — | 24 | 27 |
| `--smp 1 --int --timeout 3 --release --debug-console` | 11, 19 | 12, 20 | 17 | 25 | 28 |

Selected lines, in their original order, from the debug console-enabled run:

```text
Taking exception 2 [SVC] on CPU 0
...from EL0 to EL1
hello from userspace
Taking exception 2 [SVC] on CPU 0
...from EL0 to EL1
tyrne: userspace task exited
tyrne: all tasks complete
```

### Phase C planning follow-up — 2026-12-12

The maintainer requested a detailed preflight while B.2 closure remains in review. The [review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) records thirteen planning findings and their dispositions. The [Phase C index](../phase-c/README.md) now scopes nine Draft contracts, T-077–T-085, covering the existing C1–C5 milestones. Every one of the 59 current readiness rows retains its origin and gains a concrete owner; the 46 original review anchors and 29 polish suggestions remain historical source material with dated current-action overrides. Neither those Drafts nor this follow-up opens a milestone or changes T-074's status.

T-077 owns the exact merged-source baseline refresh after T-075's verified, authorized closure. The original measurements above remain attributed to `eea7369`; no runtime result is rerun or replaced by this documentation review. The first C design must inherit T-067's actual authorized B.2 evidence disposition, rather than treating host tests or a synthetic parser control as combined real-EL0 rejection evidence.

### Completion — 2026-12-12

The maintainer authorized completion after [PR 50 integration and verification](../../reports/2026-12-12-pr50-merged-source.md) at `ad62fca`.
