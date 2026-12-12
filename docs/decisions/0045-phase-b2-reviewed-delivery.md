# 0045 — Reviewed delivery of the remaining Phase B.2 work

- **Status:** Accepted
- **Date:** 2026-12-12
- **Deciders:** @cemililik

## Context

The maintainer requested the remaining Phase B.2 work on `development`, with two fresh independent review rounds per implementation step and one PR after the work is ready. The ordinary task rule requires prerequisites to be `Done`, which requires maintainer-authorized merge. [ADR-0040](0040-phase-b2-consolidation-bridge.md) and [ADR-0043](0043-documentation-corpus-consistency.md) provide reviewed-execution exceptions for the completed B.2-1 and B.2-2 sequences only. Several remaining tasks, including the typed-address and capability chains and the final readiness work, cannot follow both the ordinary prerequisite rule and the requested single-PR sequence.

## Decision drivers

- Retain the maintainer's merge and `Done` authority and the whole-phase C/D gate.
- Give every dependency a reviewed, tested revision before a successor edits the same surface.
- Keep the capability, syscall and memory-management changes independently assessable without requiring one PR per task.

## Considered options

1. **A — Separate merged batches.** Use the ordinary prerequisite rule and wait for maintainer merge and completion authorization at each dependency boundary.
2. **B — Extend the existing reviewed-execution pattern for this delivery.** Run ordered steps on `development` and satisfy dependencies with reviewed implementation evidence before the final PR.
3. **C — Defer all review to the combined PR.** Use a green development tree as the only prerequisite and review the combined implementation at the end.

## Decision outcome

Chosen option: **Option B**. This exception applies only to the remaining work in the [Phase B.2 delivery plan](../analysis/reports/2026-12-12-phase-b2-remaining-preflight-and-plan.md), including any readiness pull-forward admitted through T-074 and explicitly added to T-075's dependencies. It extends ADR-0040's execution policy within B.2 and preserves the scope, exit bar, ADR requirements and the dependency rules outside this delivery.

1. Start each task with a source recheck and a settled acceptance contract. The maintainer explicitly delegated Phase B.2 decisions for this delivery on 2026-12-12. Record the reasoning, review the proposal and accept it in a separate commit before dependent implementation. The delegation covers this phase's technical decisions and does not transfer merge or `Done` authority. Use the task index's hard dependencies and the plan's review boundaries.
2. On `development`, commit each implementation step after its applicable local checks. Run separate ordinary code and security reviews for sensitive changes, using fresh independent agents in both rounds. Fix verified findings, commit the fixes and give round two the cumulative committed revision. Confirm round-two fixes on their committed source before advancing. A materially changed design or unresolved verified finding returns to review. An agent's review is recorded as such. The maintainer's applicable solo-phase review and merge authorization remain PR gates.
3. A dependent step may start after the prerequisite is committed, has passed its applicable checks and both independent rounds, and has no unresolved verified finding on the reviewed cumulative source. The prerequisite may still be `In Review`. Keep each completion criterion and evidence source traceable to its owning task. The exception ends with this delivery.
4. Prepare [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md)'s verification report, consolidated reviews, final test matrix and post-merge update list before the PR handoff. The pre-merge report attributes proposed fixes to task IDs and reviewed commits. It leaves PR merge, first-main evidence, live pointer restoration and `Done` criteria open. T-075 may reach `In Review` once the pre-merge package is ready. After the maintainer merges the implementation PR, verify the actual merged source, complete the merge attribution and first-main evidence, and obtain explicit completion authorization. The authorized closure update records the task promotions and live pointer changes on `development`, with the merge SHA distinct from the bookkeeping commit. That update follows the B.2-2 bookkeeping precedent and does not itself advance `main`. Scope reduction under ADR-0040 rule 8 still requires a superseding ADR.
5. For this delivery only, run ADR-0040 rule 8's scope checkpoint after the HIGH correctness work has passed the reviewed dependency gate above and the existing CI gates remain in effect. Acceptance delegates recording the checkpoint on that evidence and authorizes continuation with the whole Accepted scope if the evidence supports it. Any proposed scope change or material unresolved result returns to the maintainer before dependent work.

### Simulation

Not applicable — this decision governs review and dependency sequencing.

### Dependency chain

1. [T-037](../analysis/tasks/phase-b2/T-037-userland-bare-metal-cfg-gate.md), [T-030](../analysis/tasks/phase-b2/T-030-ci-release-profile-gate.md) and [T-034](../analysis/tasks/phase-b2/T-034-ci-qemu-smoke-job.md) provide the completed bare-metal prerequisite and verification gates.
2. The [remaining-work plan](../analysis/reports/2026-12-12-phase-b2-remaining-preflight-and-plan.md#implementation-order) orders all existing task slots from the [B.2 task index](../analysis/tasks/phase-b2/README.md), starting with [T-038](../analysis/tasks/phase-b2/T-038-console-write-x2-clobber.md). The index records the temporary dependency rule when this decision is Accepted.
3. [T-074](../analysis/tasks/phase-b2/T-074-phase-c-readiness-sweep.md) prepares Phase C using the reviewed B.2 tree. [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md) owns the final verification and maintainer-authorized closure.

## Consequences

### Positive

- The maintainer can review a single PR while the commit and evidence trail separates the higher-risk changes.
- Dependent work can proceed after the prerequisite's behavior has been independently checked on committed source.

### Negative

- The final PR is larger than the separate-batch alternative. The step log and source-bound reports provide a review order, and final integrated verification checks interactions across steps.
- A later fix can invalidate earlier evidence. Re-run and re-review affected gates when the relevant source or contract changes.

### Neutral

- The existing approval, branch protection, ADR, archival and phase-exit policies still apply. No permission to publish, force-push, merge or change repository settings follows from accepting this decision.

## Pros and cons of the options

### Option A — Separate merged batches

- Pro: Smaller PRs use the ordinary dependency rule and get earlier merged-main results.
- Con: Requires multiple maintainer reviews and merges before dependent implementation, contrary to the requested delivery sequence.

### Option B — Reviewed execution on development

- Pro: Retains independent step evidence and fits a single final PR.
- Con: Requires source tracking, integrated verification and explicit separation of pre- and post-merge evidence.

### Option C — One integrated review only

- Pro: Minimizes review coordination during implementation.
- Con: Lets changes accumulate on unreviewed assumptions and makes regressions at the memory and capability boundaries harder to isolate.

## References

- [ADR-0040](0040-phase-b2-consolidation-bridge.md) and [ADR-0043](0043-documentation-corpus-consistency.md), previous reviewed-execution policies.
- [Task lifecycle](../analysis/tasks/README.md#lifecycle), [code review](../standards/code-review.md) and [security review](../standards/security-review.md).
