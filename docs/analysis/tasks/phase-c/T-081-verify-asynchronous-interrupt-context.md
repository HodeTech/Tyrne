# T-081 — Verify asynchronous interrupt context

- **Phase:** C
- **Milestone:** C3
- **Status:** Done
- **Created:** 2026-12-12
- **date_done:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-080](T-080-establish-per-core-task-ownership.md)
- **Informs:** [T-082](T-082-enable-preemptive-scheduling.md)
- **ADRs required:** [ADR-C3-scheduler-topology](../../../roadmap/phases/phase-c.md#adr-c3-scheduler-topology) filed as [ADR-0052](../../../decisions/0052-pinned-preemption.md), requiring Acceptance before dependent implementation

---

## User story

As the IRQ entry path, I want a complete supported asynchronous context and verified timer delivery, so that the first interrupt cannot corrupt the interrupted execution before scheduling is introduced.

## Context

ADR-0048 preserves returning SVC state, while cooperative context switching preserves only a callee-saved subset. Neither proves asynchronous IRQ safety. Reserved IRQ frame bytes must be initialized before a full Rust frame reference is formed; timer and PPI state are core-local.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. [T-075](../phase-b2/T-075-phase-b2-closure.md) records authorized B.2 closure. [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) governs local execution. The maintainer retains final review and completion authority.

## Acceptance criteria

- [x] File and obtain Acceptance for the C3 ADR before implementation, including scheduler topology, C4-compatible affinity/migration, kernel preemption or safe points, full context requirements, IRQ nesting and interim fault-stop policy, with first-entry/syscall/exit/idle transition simulations.
- [x] Implement initialized, aligned asynchronous frame storage and ADR-0046 layout pins. Protect all state required for any interrupted EL, including compiler FP/SIMD use, before enabling the first new IRQ; enforce and test any unsupported-register/use restriction.
- [x] Implement core-local timer/PPI setup, real IRQ entry/return, source rearm, complete acknowledgement/EOI ordering and spurious/no-EOI behavior without enabling scheduling. Restrict the fixture to isolated per-core state, immutable inputs and bounded failure until the interim stop protocol protects shared mutation. Observe actual entry with a task TTBR0 active and TTBR1 kernel reachability intact.
- [x] Distinct sentinels verify GPR/system, FP/SIMD and FPCR/FPSR preservation on supported interrupted paths. Establish EL0 thread-ID save/restore requirements and core-local-register protection for T-082; synchronous ADR-0048 coverage remains separate.
- [x] Bound compiled SP_EL1 use for the selected worst path, including the retained 272-byte GPR plus 528-byte SVC spill and allowed IRQ nesting; use runtime canaries/high-water evidence and validate DAIF restoration and no repeated unacknowledged timer storm.
- [x] Record 1/2/4-core delivery evidence with timeout and unexpected-exception controls, applicable profiles/features and exact ELF identity; update exception/HAL architecture and unsafe audits before T-082 enables preemption.

## Out of scope

Task selection/preemption, remote IPC, silently extending the v1 syscall ABI, or claiming host fake IRQ delivery verifies the assembly trampoline.

## Approach

Separate IRQ correctness from scheduler changes. First establish frame/state and mask policy; then unmask a bounded timer source and verify return/rearm on each participating core. State restrictions are implementation contracts, not consequences of the no-floating-point lint.

## Definition of done

- [x] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [x] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` and affected userland clippy pass; host tests and the task-specific guest/Miri checks pass.
- [x] Any unsafe/assembly change follows [unsafe-policy.md](../../../standards/unsafe-policy.md), updates the [audit log](../../../audits/unsafe-log.md), and completes ordinary and separate security review before dependency completion.
- [x] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [x] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-06/07/10. A valid interrupt marker alone is insufficient: verify preservation, return, source state and stack bounds on the actual compiled path.

No numeric ADR is reserved by this draft. [ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
| 2026-12-12 | Codex | ADR-0052 simulation mapping in row order. 1. Admission and first-entry observations. 2. EL0 and EL1 IRQ, register, stack and spurious controls. 3–5. T-082 rotation, suspension, retirement, idle and stop tests. |
| 2026-12-12 | Independent design reviewers | [Code](../../reviews/code-reviews/2026-12-12-phase-c-scheduler-design.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-scheduler-design.md) reviewed ADR-0052 in two rounds. Implementation gates remain open. |
| 2026-12-12 | Codex and two independent rounds | [Implementation, evidence and corrections](../../reviews/code-reviews/2026-12-12-phase-c-irq.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-irq.md). In Review pending maintainer integration. |
| 2026-12-12 | Codex, after maintainer authorization | Done after the [independent approval review](../../reports/2026-12-12-pr51-approval.md) and [PR 51 merge and first-main checks](../../reports/2026-12-12-pr51-merged-source.md) at `c9f97e2`. |
