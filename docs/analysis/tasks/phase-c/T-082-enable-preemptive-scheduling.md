# T-082 — Enable preemptive scheduling

- **Phase:** C
- **Milestone:** C3
- **Status:** Done
- **Created:** 2026-12-12
- **date_done:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-081](T-081-verify-asynchronous-interrupt-context.md)
- **Informs:** [T-083](T-083-implement-cross-core-ipc.md)
- **ADRs required:** [ADR-C3-scheduler-topology](../../../roadmap/phases/phase-c.md#adr-c3-scheduler-topology) filed as [ADR-0052](../../../decisions/0052-pinned-preemption.md), requiring Acceptance before dependent implementation

---

## User story

As runnable EL0 tasks, we want timer-driven progress without voluntarily yielding, so that CPU-bound work cannot monopolize a core or corrupt another task's state.

## Context

T-081 proves IRQ entry without scheduling. B6 supplies one hello task, so preemption needs new trusted CPU-bound fixtures. Concurrent dispatch also exposes IPC/caller lifetime, direct-map copies and panic behavior that were safe only under the prior single-core execution model.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. [T-075](../phase-b2/T-075-phase-b2-closure.md) records authorized B.2 closure. [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) governs local execution. The maintainer retains final review and completion authority.

## Acceptance criteria

- [x] Implement the Accepted C3 selection, ownership and preemption policy, including full task state, thread-ID state, time slices and supported kernel interruption/safe points. No task runs twice or retains shared guards/references across a switch; conflicting interrupted borrows cannot be reentered.
- [x] Two trusted CPU-bound EL0 tasks that never yield alternate on the same core on 1/2/4-core runs. On 2/4 cores an independent peer makes overlapping progress. Distinct register/control/thread-ID sentinels survive repeated preemption, mixed SVC/exit and supported EL1 interruption.
- [x] Preserve capability authority and IPC queue/wait consistency at every interrupted commit, failed send and matching cancellation. Enforce the stable caller and pre-C5 copy/backing/AS restrictions from T-080, including fallback and perf paths.
- [x] Implement the Accepted interim panic/non-SVC fault quiescence before concurrent shared mutation; peers cannot continue unsafe access after the stop boundary. Enforce the lifecycle decision before any slot reuse, repeated loading or capacity change.
- [x] Idle atomically rechecks work before WFI and has a verified interrupt/mask wake source. Exercise first dispatch, last exit, ready-versus-idle and wake races, nested mask restoration and worst-case retained SVC/IRQ stack bounds.
- [x] Discharge [T-067](../phase-b2/T-067-adversarial-el0-smoke-image.md) before expanding production EL0 capability authority, buffer handling or image trust. Obtain real EL0 SVC rejection evidence for out-of-window, later-unmapped cross-page and supervisor-only reads with console authority enabled, plus stale IPC handles. Verify typed failures and no partial effect. Record disabled decode, host checks and synthetic parser controls separately.
- [x] Record bounded 1/2/4-core debug/release and applicable feature/perf tests with unexpected-fault controls, source/ELF identity and one-core regression. Update architecture/audits and complete C3 review before T-083.

## Out of scope

Changing v1 observable IPC semantics without a decision, untrusted general loaders, cross-core task migration contrary to the ADR, full supervision or live shared-AS mutation before C5.

## Approach

Build on the verified IRQ path and enforce ownership/stop restrictions before enabling concurrent selection. Use deterministic host interleavings for reusable transactions and real non-yielding EL0 fixtures for the scheduling claim; avoid a precise TCG wall-clock fairness threshold.

## Definition of done

- [x] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [x] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` and affected userland clippy pass; host tests and the task-specific guest/Miri checks pass.
- [x] Any unsafe/assembly change follows [unsafe-policy.md](../../../standards/unsafe-policy.md), updates the [audit log](../../../audits/unsafe-log.md), and completes ordinary and separate security review before dependency completion.
- [x] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [x] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-05/07/08/09/10/11/12. T-067 evidence is an exposure gate, not a retrospective waiver of B.2 acceptance; this planning task does not mark that dependency Done.

No numeric ADR is reserved by this draft. [ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
| 2026-12-12 | Codex and two independent rounds | [Implementation, evidence and corrections](../../reviews/code-reviews/2026-12-12-phase-c-preempt.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-preempt.md). In Review pending maintainer integration. |
| 2026-12-12 | Codex, after maintainer authorization | Done after the [independent approval review](../../reports/2026-12-12-pr51-approval.md) and [PR 51 merge and first-main checks](../../reports/2026-12-12-pr51-merged-source.md) at `c9f97e2`. |
