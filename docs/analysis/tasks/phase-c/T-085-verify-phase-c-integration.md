# T-085 — Verify Phase C integration

- **Phase:** C
- **Milestone:** C5
- **Status:** Done
- **Created:** 2026-12-12
- **date_done:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-084](T-084-complete-cross-core-memory-protocol.md)
- **Informs:** [Phase C closure](../../../roadmap/phases/phase-c.md#phase-c-closure), [T-086](../phase-d/T-086-decide-pi4-boot-flow.md) as a comparison baseline and [D8 hardware parity](../../../roadmap/phases/phase-d.md#milestone-d8--qemu-parity-on-pi-4), [T-090](../phase-e/T-090-decide-fixed-services.md) as the service baseline
- **ADRs required:** none beyond the Accepted milestone decisions; changed designs require their own decision

---

## User story

As the maintainer, I want one source-bound integration and review packet, so that Phase C closes only when its combined behavior and remaining hardware obligations are demonstrated.

## Context

Milestone evidence must compose on the final source. Rendezvous, host models, IRQ markers, IPC tests and TLB acknowledgement counts each prove different properties. D may overlap C after B.2; only actual hardware verification can support D's Phase C parity claim.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. [T-075](../phase-b2/T-075-phase-b2-closure.md) records authorized B.2 closure. [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) governs local execution. The maintainer retains final review and completion authority.

## Acceptance criteria

- [x] The five filed purpose-identity ADRs received Acceptance before implementation. The ledger records ADR-0051’s two scoped supersessions. All C1–C5 task/milestone criteria have reviewed dispositions on the final source. Reconcile task/index statuses, dependencies and every readiness row without claiming a planned algorithm was implemented.
- [x] Run the required host, clippy, build, stable/release, Miri, coverage and applicable feature/perf gates, preserving source/tool/ELF identity and raw evidence under ADR-0044. Explain changes against T-077's opening baseline; ordinary smoke and perf fixtures remain separately attributed.
- [x] A combined bounded QEMU matrix uses one core for compatibility/control cases and 2/4 cores to demonstrate unique rendezvous, non-yielding preemption, state preservation, core-local timer/EOI, idle wake, capability-gated EL0 remote IPC, stop behavior and cross-core memory completion/reuse. Record unexpected-fault counts, rejection controls and the applicable debug/release/console combinations.
- [x] Reconcile all source audit tags and unsafe entries in both directions, lock/IRQ/switch contracts and architecture/threat documentation. Resolve or record exposure-bound dispositions for lifecycle, finite generations, revocation, kernel section permissions, loader trust and stack limits.
- [x] File business, separate security and performance reviews under the existing master plans, complete required correction rounds and index their artifacts. Preserve the five milestone review records; bind the final integrated verdict to the actual reviewed source.
- [x] The closure report declares the exact C/D baseline and hardware validation owed by D8, with actionable carry-forwards and triggers. Record PR/merge/first-main evidence and explicit maintainer completion authorization before changing Phase C to Closed or this integration task to Done. Earlier C tasks follow their ordinary reviewed completion gates.

## Out of scope

Closing Phase C during planning, declaring Pi parity from QEMU results, waiving a milestone review, or adding CI tools/dependencies/settings without their own approved scope.

## Approach

Integrate the already reviewed milestones, then exercise the combined runtime on the same immutable candidate. Use the existing review/evidence conventions and separate measured behavior from host/synthetic controls. Stage final status changes only after the actual closure conditions hold.

## Definition of done

- [x] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [x] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` and affected userland clippy pass; host tests and the task-specific guest/Miri checks pass.
- [x] Any unsafe/assembly change follows [unsafe-policy.md](../../../standards/unsafe-policy.md), updates the [audit log](../../../audits/unsafe-log.md), and completes ordinary and separate security review before dependency completion.
- [x] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [x] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-10/12/13. No new ADR is automatically required for this evidence task; any changed design reopens its own decision workflow.

No numeric ADR is reserved by this draft. [ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
| 2026-12-12 | Codex | Integrated `ad9b8f6` with all 14 local groups passing. The [verification packet](../../reports/2026-12-12-phase-c-verification.md) records both archives, the architecture and readiness sweep, and the physical handoff. Moved to In Review. Final review and authorization remain separate gates. |
| 2026-12-12 | integration_r1_code, integration_r1_security, integration_r1_evidence | Reviewed `4cb5913`, then approved the corrections at `35bd4e6`. The [packet](../../reports/2026-12-12-phase-c-verification.md) now binds the rerun, including the readback witnesses, active audit reconciliation and recorded host retry. |
| 2026-12-12 | integration_r2_code and integration_r2_security | Rechecked `41d1697` with the pending-probe order forced, a pinned single-CPU harness and the relative identity contract clarified. The [recheck](../../reports/2026-12-12-phase-c-verification.md#second-round-recheck) records the affected reruns. |
| 2026-12-12 | Fresh second round | [Code and evidence](../../reviews/code-reviews/2026-12-12-phase-c-integration.md) and [security](../../reviews/security-reviews/2026-12-12-phase-c-integration.md) record both independent verdicts. Local integration review complete. Maintainer PR review, merge, first-main verification and explicit completion authorization remain open. |
| 2026-12-12 | Codex, after maintainer authorization | Done after the [independent approval review](../../reports/2026-12-12-pr51-approval.md) and [PR 51 merge and first-main checks](../../reports/2026-12-12-pr51-merged-source.md) at `c9f97e2`. |

## PR 51 clarification, 2026-12-12

[PR 51 recheck](../../reports/2026-12-12-pr51-recheck.md) and [control coverage](../../reports/2026-12-12-phase-c-checklist.md). ADR-0055 steps 0–4 map to admission, saved masks, exception origin, handoff and idle selection. ADR-0056 steps 1–4 map to the owner arm, cancel, re-arm and foreign-handle controls. Maintainer review, merge, first-main verification and explicit closure authorization were still outstanding at that checkpoint.

## PR 51 scope decisions, 2026-12-12

The maintainer explicitly approved two limited decisions during the second PR review.

- Keep actionlint for workflow validation only, at the pinned version and SHA-256 in [CI](../../../../.github/workflows/ci.yml). The change first appeared in `43a62aa`. Approval starts with this review and does not backdate that installation. Include the original change in both new reviews. No other tool, runtime dependency or settings change is covered.
- For PR 51 alone retain the raw evidence in two owner-only directories on this machine under the [local recovery procedure](../../reports/2026-12-12-pr51-recheck.md#evidence-access-and-recovery). The maintainer accepts loss of both copies on machine failure. This is a scoped exception to independent recovery, with no public upload, history rewrite or payload deletion. A fresh clone has the catalog and reproduction procedures only. Later deliveries retain their ordinary storage requirements.

The [delivery rider](../../../decisions/0049-phase-c-reviewed-delivery.md#delivery-record-for-pr-51-2026-12-12) preserves the earlier sequencing exception record. These decisions grant no phase completion or merge approval.

## PR 51 second review, 2026-12-12

The [second corrective review](../../reports/2026-12-12-pr51-second-review.md) binds the two rounds to their source revisions and records the outcomes of the approved scope checks. The [current 33 controls](../../reports/2026-12-12-phase-c-checklist.md#second-corrective-candidate) retain the fixed-workload exhaustion limitation. At this checkpoint all nine tasks remained In Review pending integration.

## Completion, 2026-12-12

The maintainer merged [PR 51](https://github.com/HodeTech/Tyrne/pull/51) as `c9f97e2` and then explicitly authorized completion.
The [first main run](https://github.com/HodeTech/Tyrne/actions/runs/49019702402) passed on attempt one.
The [closure record](../../reports/2026-12-12-pr51-merged-source.md) discharges the final criterion, records the squash trailer limitation and fixes the C/D comparison tree.
The [business review](../../reviews/business-reviews/2026-12-12-phase-c-closure.md) includes the merged UART trace.
D8 must verify the full C1–C5 contract on physical hardware.
