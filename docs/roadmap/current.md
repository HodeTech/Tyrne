# Current focus

The live pointer to selected work, task states and review triggers. Dated banners and earlier live-state/Notes snapshots are preserved in [current-archive.md](current-archive.md); the full plan is in [phases/](phases/).

<!-- current-state:start -->
## Live state — 2026-12-12

- **Active phase:** [B.2 — Consolidation & Hardening](phases/phase-b2.md), mandatory whole-phase gate before C/D under [ADR-0040](../decisions/0040-phase-b2-consolidation-bridge.md). Phase C and D remain gated.
- **Selected track:** B.2-5 final audit and readiness reviewed.
- **Active task:** None. The integrated T-075 candidate is In Review.
- **Working branch:** development, as requested by the maintainer.
- **Last completed work:** Track B.2-2 / T-045–T-056, Done on 2026-10-16 (Europe/Istanbul) after [PR49](https://github.com/HodeTech/Tyrne/pull/49) merge at `52fa323`, verified first-main gates and explicit authorization. Track B.2-1 / T-030–T-037 remains Done after PR48.
- **Historical completion:** [T-029](../analysis/tasks/phase-b/T-029-perf-microbench.md), Phase 1 [PR #44](https://github.com/HodeTech/Tyrne/pull/44) and Phase 2 [PR #45](https://github.com/HodeTech/Tyrne/pull/45), both merged 2026-06-01. Its recovered dated banner is in the archive.
- **Last completed milestone:** B6 / Phase B, closed by [PR #43](https://github.com/HodeTech/Tyrne/pull/43) on 2026-06-01 at `ca932ac`; b6-closure is merged and retired. No Phase B closure review remains pending.
- **In review:** T-038–T-044 and T-057–T-076. **Phase inventory:** 47 tasks — 20 Done, 27 In Review; see the [task index](../analysis/tasks/phase-b2/README.md).

### Selected task states

| Task | Status |
|------|--------|
| [T-069](../analysis/tasks/phase-b2/T-069-unsafe-log-corrections.md) | In Review |
| [T-070](../analysis/tasks/phase-b2/T-070-trap-frame-offset-assertions.md) | In Review |
| [T-071](../analysis/tasks/phase-b2/T-071-unsafe-contract-hardening.md) | In Review |
| [T-072](../analysis/tasks/phase-b2/T-072-doc-comment-hygiene.md) | In Review |
| [T-076](../analysis/tasks/phase-b2/T-076-v1-boot-audit-and-irq-comments.md) | In Review |

### Next work and review triggers

- **Next work:** [PR 50](https://github.com/HodeTech/Tyrne/pull/50) merged at `ad62fca`. Confirm both hosted runs against the [merged-source report](../analysis/reports/2026-12-12-pr50-merged-source.md). [Candidate packet](../analysis/reports/2026-12-12-phase-b2-verification.md)
- **Next review trigger:** Record authorized closure once the first merged-main checks pass. The maintainer authorized this conditional update on 2026-12-12. [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md)
- **Phase C readiness:** The [readiness index](phases/phase-c.md#phase-c-readiness-index) supplies the implementation gates for when Phase C opens. The maintainer-requested [Phase C preflight](../analysis/reviews/business-reviews/2026-12-12-phase-c-preflight.md) records thirteen planning findings and their dispositions, with a [separate security pass](../analysis/reviews/security-reviews/2026-12-12-phase-c-preflight.md). [T-077–T-085](../analysis/tasks/phase-c/README.md) are nine Draft contracts; no C milestone is open. After T-075's verified, authorized closure, T-077 is the first design/baseline task; C runtime edits still require its Accepted decision. The [ADR-0040 scope checkpoint](../analysis/reports/2026-12-12-phase-b2-remaining-preflight-and-plan.md#scope-checkpoint) retained the full B.2 scope.

### Active decisions

[ADR-0030](../decisions/0030-syscall-abi.md), [ADR-0031](../decisions/0031-initial-syscall-set.md), [ADR-0033](../decisions/0033-kernel-high-half-migration.md), [ADR-0037](../decisions/0037-el0-entry-context.md), [ADR-0038](../decisions/0038-mmu-translate-and-user-access.md), [ADR-0039](../decisions/0039-userland-build-pipeline.md), [ADR-0040](../decisions/0040-phase-b2-consolidation-bridge.md), [ADR-0042](../decisions/0042-descriptive-test-names.md), [ADR-0043](../decisions/0043-documentation-corpus-consistency.md), [ADR-0044](../decisions/0044-review-evidence-retention.md), [ADR-0045](../decisions/0045-phase-b2-reviewed-delivery.md), [ADR-0046](../decisions/0046-compile-time-assembly-layout-checks.md), [ADR-0047](../decisions/0047-frame-provider-ownership-contract.md) and [ADR-0048](../decisions/0048-svc-fp-state-preservation.md) are Accepted. [ADR-0041](../decisions/0041-test-name-prefix-policy-recovery.md) is Superseded by ADR-0042. The [complete ADR index](../decisions/README.md) includes all filed statuses and reserved 0034. T-016 is completed history, not a draft task.

### Last reviews

- **2026-12-12:** Step 12 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step12.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step12.md) approve the corrected local candidate after both rounds. The executable source is `24b3a74`, with regression gate `619fcff` and verified comment correction `77d8f3c`.

- **2026-12-12:** both Step 11 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step11.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step11.md) rounds approve through `f8e8abb`.

- **2026-12-12:** both Step 10 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step10.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step10.md) rounds complete with committed corrections.

- **2026-12-12:** both Step 9 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step9.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step9.md) rounds complete through `6551167`. [Paired measurements](../analysis/reviews/performance-optimization-reviews/2026-12-12-phase-b2-user-copy.md) record the console improvement and generic caching trigger.

- **2026-12-12:** both Step 8 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step8.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step8.md) rounds approve through `51f8d82`.

- **2026-12-12:** both Step 7 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step7.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step7.md) rounds complete through source `89fdd4b` and audit `1f026c0`.

- **2026-12-12:** both Step 6 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step6.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step6.md) rounds complete through `19028f8`.

- **2026-12-12:** both Step 5 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step5.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step5.md) rounds complete through `8f906b1`.

- **2026-12-12:** both Step 4 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step4.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step4.md) rounds complete. Linker fixes verified through `c260142`.

- **2026-12-12:** both Step 3 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step3.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step3.md) rounds complete through `d7df7f5`, with documentation follow-up `9851c8d` verified.

- **2026-12-12:** both Step 2 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step2.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step2.md) rounds complete. Fixed source reviewed through `142317c` and the ABI wording through `4e485f1`.

- **2026-12-12:** both Step 1 [code](../analysis/reviews/code-reviews/2026-12-12-phase-b2-step1.md) and [security](../analysis/reviews/security-reviews/2026-12-12-phase-b2-step1.md) rounds complete. Reviewed fixes through `1a6b2c0`; maintainer review and merge remain open.

- **2026-10-16:** [B.2-2 completion retrospective](../analysis/reviews/business-reviews/2026-10-16-phase-b2-track2-completion.md), after PR49 merge and explicit Done authorization; first-main seven jobs/six app-15368 contexts pass, all twelve tasks and all 161 criteria complete.

- **2026-10-15:** [Track B.2-2 integrated code](../analysis/reviews/code-reviews/2026-10-15-phase-b2-track2-integration.md) and [separate security](../analysis/reviews/security-reviews/2026-10-15-phase-b2-track2-integration.md), both fresh rounds complete at7d1eca0. One Low README-target finding fixed/verified, zero unresolved findings. Twelve tasks In Review; human SECURITY wording and PR merge remain.

- **2026-10-15:** [T-056 Step12 code](../analysis/reviews/code-reviews/2026-10-15-t056-integration.md) and [separate security](../analysis/reviews/security-reviews/2026-10-15-t056-integration.md), both rounds complete at4044b79; all nine groups closed. Exact-source hosted evidence passes; later final-tip/Step 13 gates remain.

- **2026-10-15:** [T-056 Step11 both code rounds](../analysis/reviews/code-reviews/2026-10-13-t056-parser.md) and [separate security rounds](../analysis/reviews/security-reviews/2026-10-13-t056-parser.md), with explicitly attributed replacement R2 committed-fix verification at830de9d; all verified findings closed. Full task/remaining CI/hosted delivery is pending.

- **2026-10-13:** latest completed step, [T-047 both fresh code/security rounds](../analysis/reviews/code-reviews/2026-10-13-t047-roadmap-state-reconciliation.md); zero confirmed or unresolved source findings. Earlier B.2-2 steps are linked by the [code](../analysis/reviews/code-reviews/README.md) and [security](../analysis/reviews/security-reviews/README.md) indexes.
- **2026-10-12:** [Track B.2-1 completion retrospective](../analysis/reviews/business-reviews/2026-10-12-phase-b2-track1-completion.md), after PR #48 merge and verified merged-main gates.
- **2026-07-15:** full-repository review, a local-only document that is not in the repository. [Phase B.2](phases/phase-b2.md) and its [task corpus](../analysis/tasks/phase-b2/README.md) are self-contained; no private-file link is needed to execute their contracts.
- **2026-06-01:** [Phase B business closure](../analysis/reviews/business-reviews/2026-06-01-phase-b-closure.md), [consolidated seam security review](../analysis/reviews/security-reviews/2026-06-01-phase-b-closure.md), [T-028 EL0 security review](../analysis/reviews/security-reviews/2026-06-01-T-028-el0-userspace-wireup.md) and [B6 performance baseline](../analysis/reviews/performance-optimization-reviews/2026-06-01-B6-closure.md).
- **2026-05-31:** [T-022 high-half security review](../analysis/reviews/security-reviews/2026-05-31-T-022-high-half-migration.md). Its review date is distinct from PR36's May 30 integration date.

### Notes

The [unsafe log](../audits/unsafe-log.md) has 33 entries: 32 Active, one Removed (0012), recounted 2026-10-13 in the [source inventory](../analysis/reports/2026-10-16-pr49-evidence-catalog.md#dataset-2026-10-13-t047-verification-evidence "Archived member: docs/analysis/reports/2026-10-13-t047-verification-evidence/semantic-baseline.json"). This metadata inventory is not a new unsafe audit or runtime security proof. B.2-2 Done promotions now rest on actual PR49 merge and explicit maintainer authorization; future task promotions retain their own review/merge gates.

<!-- current-state:end -->

> **Evidence migration (2026-10-16).** Raw evidence links now open the [immutable archive catalog](../analysis/reports/2026-10-16-pr49-evidence-catalog.md). Each link title retains its exact archived member path. Original verdicts, measurements, limitations and execution SHA identities remain historical; the archive bundle restores their original source.
