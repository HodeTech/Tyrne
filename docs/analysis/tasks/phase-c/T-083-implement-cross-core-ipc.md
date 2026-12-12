# T-083 — Implement cross-core IPC

- **Phase:** C
- **Milestone:** C4
- **Status:** Done
- **Created:** 2026-12-12
- **date_done:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-082](T-082-enable-preemptive-scheduling.md)
- **Informs:** [T-084](T-084-complete-cross-core-memory-protocol.md)
- **ADRs required:** [ADR-C4-cross-core-wakeup](../../../roadmap/phases/phase-c.md#adr-c4-cross-core-wakeup) filed as [ADR-0053](../../../decisions/0053-cross-core-ipc.md), requiring Acceptance before dependent implementation

---

## User story

As tasks on separate cores, we want capability-gated request/reply and reliable remote wakeup, so that communication works even when the receiver's core is idle.

## Context

Existing EL0 send/recv call bare IPC primitives; the EL1 demo's receive bridge does not define EL0 scheduling semantics. GICv2 SGI completion also requires source information from the acknowledgement token, which cannot be reconstructed from the logical INTID alone.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. [T-075](../phase-b2/T-075-phase-b2-closure.md) records authorized B.2 closure. [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) governs local execution. The maintainer retains final review and completion authority.

## Acceptance criteria

- [x] File and obtain Acceptance for the C4 ADR before implementation: EL0 scheduling/ABI behavior, waiter identity, linearization, enqueue-before-notify ordering and sleep recheck. Reconcile ADR-0030/0031 and SDK behavior for any observable blocking change; keep migration outside scope unless explicitly changed. Reassess [ADR-0023](../../../decisions/0023-cross-table-capability-revocation-policy.md) before the first delegation requiring cross-table revocation.
- [x] Implement online-target validation and reserved SGIs, preserving the full matching GICv2 acknowledgement token through EOI. Test both directions, repeated same-ID sources, invalid/offline targets and spurious/no-EOI controls.
- [x] Real EL0 cross-core request/reply succeeds with busy peers and a WFI-idle receiver core. Prove SGI wake independently of periodic timer wakeups. Capability/endpoint commit precedes runnable publication; no held lock blocks a switch or an IPI completion that needs that lock.
- [x] Transfer/no-transfer, depth-one QueueFull, full receiver table, stale/wrong-kind/missing rights, retry, identity-bound cancellation and duplicate wake preserve capability ownership, caller isolation and single dispatch.
- [x] Deterministic host interleavings cover commit-versus-sleep and notify-versus-recheck; bounded repeated 2/4-core guests detect lost wake, deadlock and duplicated readiness with explicit timeout and rejection controls.
- [x] Refine the T-082 stop protocol using panic/fault IPIs without weakening quiescence or waiting on a possibly failed lock; diagnostics remain bounded, per-core attributable and capability-redacted.
- [x] Record applicable profiles/features and source/ELF identities with same-core/one-core regressions; reconcile IPC/scheduler/HAL/security documentation and unsafe audits and complete C4 review before T-084.

## Out of scope

Queue-depth redesign, endpoint badges, cross-table revocation, migration, unreviewed ABI changes or claiming send_ipi alone completes the protocol.

## Approach

Design the whole endpoint/capability/scheduler transition, then adapt the HAL token lifecycle and transport. Keep failure/rollback behavior explicit before introducing the remote notification. Reuse the accepted interim stop boundary while changing its delivery mechanism.

## Definition of done

- [x] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [x] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` and affected userland clippy pass; host tests and the task-specific guest/Miri checks pass.
- [x] Any unsafe/assembly change follows [unsafe-policy.md](../../../standards/unsafe-policy.md), updates the [audit log](../../../audits/unsafe-log.md), and completes ordinary and separate security review before dependency completion.
- [x] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [x] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-06/08/09/10. QueueFull must preserve a capability already taken from its source or avoid taking it before a protected commit; a bare early return is insufficient.

The proposal is filed as [ADR-0053](../../../decisions/0053-cross-core-ipc.md). [ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
| 2026-12-12 | Codex | ADR-0053 simulation mapping in row order. 1–2 → host `delivery_and_idle_interleavings`, real pending/yield handoff and UNSAFE-2026-0043/0044. 3 → `exact_owner_controls_wait_cancel_and_delivery_through_retry` and pinned dispatcher tests. 4 → directed routing and completion tests, banked GIC traces, timer-disabled positives and withheld-notification negatives for work and stop. 5 → panic inside the domain, post-commit fault, contending peer, failure during normal stop and missing-report controls. Audit rows 1–5 against UNSAFE-2026-0019, 0035, 0040–0044 and planned 0045. Reassess ADR-0034 with the actual C4 grants before exposure. |
| 2026-12-12 | Independent design reviewers | [Code](../../reviews/code-reviews/2026-12-12-phase-c-wake-design.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-wake-design.md) reviewed ADR-0053 in two rounds. Implementation gates remain open. |
| 2026-12-12 | Codex and two independent rounds | [Implementation, evidence and corrections](../../reviews/code-reviews/2026-12-12-phase-c-remote.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-remote.md). In Review pending maintainer integration. |
| 2026-12-12 | Codex, after maintainer authorization | Done after the [independent approval review](../../reports/2026-12-12-pr51-approval.md) and [PR 51 merge and first-main checks](../../reports/2026-12-12-pr51-merged-source.md) at `c9f97e2`. |
