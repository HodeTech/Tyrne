# T-075 — Close Phase B.2

- **Phase:** B.2
- **Milestone:** B.2 closure
- **Status:** Done
- **Created:** 2026-10-11
- **date_done:** 2026-12-12
- **Author:** Claude (AI agent), opened on behalf of @cemililik
- **Dependencies:** every Phase B.2 task except the two optional polish tasks — [T-030](T-030-ci-release-profile-gate.md) to [T-035](T-035-ci-hygiene-tail.md), [T-037](T-037-userland-bare-metal-cfg-gate.md) to [T-055](T-055-adr-append-only-corrections.md), [T-057](T-057-typed-addresses-phys-virt.md) to [T-074](T-074-phase-c-readiness-sweep.md), [T-076](T-076-v1-boot-audit-and-irq-comments.md), and every task numbered T-077 or later opened in `docs/analysis/tasks/phase-b2/` (an open-ended clause for IDs that do not exist yet, which mechanical checks such as T-056's must exempt; for example items pulled forward by T-074, which adds each one to this list when it opens it); [T-036](T-036-ci-arm64-host-check-job.md) and [T-056](T-056-docs-consistency-automation.md) are optional and, if still open, become recorded carry-forwards
- **Informs:** [T-077](../phase-c/T-077-decide-secondary-start-contract.md) for C1 and [T-086](../phase-d/T-086-decide-pi4-boot-flow.md) for D1
- **ADRs required:** [ADR-0040](../../../decisions/0040-phase-b2-consolidation-bridge.md) (closing revision note), [ADR-0045](../../../decisions/0045-phase-b2-reviewed-delivery.md) (reviewed delivery), [ADR-0048](../../../decisions/0048-svc-fp-state-preservation.md) (integrated SVC register-state finding)

---

## User story

As the maintainer, I want Phase B.2 closed with evidence — every finding accounted for, the full gate matrix green on the final tree, and the roadmap pointers restored — so that Phase C opens on a base whose gates are real and whose documents can be trusted.

## Context

Opened under [ADR-0040](../../../decisions/0040-phase-b2-consolidation-bridge.md), which defines the B.2 exit bar as the acceptance criteria of Tracks B.2-1…B.2-6 and requires a closure that goes beyond the usual ADR-0013 business review: a verification report covering all 141 items (the source review of 2026-07-15 was static analysis; nothing in it was compiled or run), a security review of the phase's `unsafe`/asm/capability changes, and a regression check. The Phase B closure quartet ([retrospective](../../reviews/business-reviews/2026-06-01-phase-b-closure.md), consolidated security review, performance baseline, guide) is the precedent. The 2026-10-11 baseline the final matrix is compared with: 366 host tests (46 hal, 259 kernel, 58 test-hal, 3 doc), `hello.bin` 117 bytes, smoke boot-to-end ≈ 4.7 ms with exactly 2 SVC exceptions, llvm-cov 96.31 % regions / 95.87 % lines, Miri 0 UB on kernel/hal/test-hal, 33 unsafe-log entries (32 Active, 1 Removed).

## Acceptance criteria

### Pre-merge candidate

The [verification packet](../../reports/2026-12-12-phase-b2-verification.md) binds the full gate matrix, raw evidence and independent reviews to their candidate revisions.

- [x] A **verification report** (under `docs/analysis/reports/`) accounts for all 141 plan items: each has a disposition, reviewed task and commit or a documented deferral with its trigger; the totals reconcile with the Track tables in [`phase-b2.md`](../../../roadmap/phases/phase-b2.md) (12 / 58 / 16 / 32 / 21 / 2); the one plan item fixed by the ADR-0040 kickoff (the `phases/README.md` living-document note) is recorded as *fixed at kickoff*.
- [x] The **full gate matrix** is run on the final tree and recorded verbatim: `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy`, userland clippy, `cargo host-test`, `cargo +stable test`, `cargo test --release`, **`cargo miri test --workspace --exclude tyrne-bsp-qemu-virt` on an arm64 host**, `tools/build-userland.sh`, `cargo kernel-build` (debug and release), `tools/smoke.sh --int`, `cargo llvm-cov`; each compared with the baseline in Context, with any difference explained.
- [x] A **consolidated security review** of Phase B.2's security-relevant changes (at least the `x2` shim fix, `console_write` bounding, `MapperFlush` discriminant, copy-user hardening and de-duplication, the `CapabilityTable`/resolve refactors, trap-frame `offset_of!` pins, the `alloc_frame` contract, the `debug-console` gate if landed, and the BSP context extraction) is filed under `docs/analysis/reviews/security-reviews/` using the [`perform-security-review`](../../../../.agents/skills/perform-security-review/SKILL.md) skill, with a verdict.
- [x] A **performance regression check** compares the SVC/`console_write` path and boot-to-end with the pre-B.2 baseline using `tools/perf-harness.sh` and the same-host control ([master plan](../../reviews/performance-optimization-reviews/master-plan.md)).
- [x] Close the verified synchronous FP/SIMD mismatch from integrated review. Verify the complete linked save and restore, general frame pointer, aligned stack use, normal SVC returns in both feature states and the paired cost. Route asynchronous preservation to C3 and physical validation to Phase D.
- [x] A **business review / retrospective** is filed under `docs/analysis/reviews/business-reviews/` following the [business master plan](../../reviews/business-reviews/master-plan.md), including what was learned about the plan-outruns-execution pattern and whether the ADR-0040 scope checkpoint was used; the closure-batch index sweep is done (all four review-family README indices list the new artefacts).
- [x] The unsafe log is consistent: audit tags in code and log cross-checked in both directions with **zero orphans**, entry/amendment counts recorded against the baseline of 33 entries and 48 amendments (`grep -c '\*\*Amendment (20' docs/audits/unsafe-log.md`, the count T-069 uses).
- [x] Verify relative links, preserve verbatim ordinary smoke and fault counts, and record both independent review rounds and their committed corrections.

### Integration and closure

The [merged-source report](../../reports/2026-12-12-pr50-merged-source.md) records the actual PR 50 merge, independent approval audit, raw trace and verified hosted results.

- [x] Record the actual publication PR and its hosted gate results. After maintainer merge, attribute this delivery's plan items to that PR and verify first merged-main CI. Reconfirm the ordinary serial trace and fault counts on the verified merged source.
- [x] Roadmap pointers are restored: `current.md` names Phase C as the active phase and B.2 as the last closed phase; `phases/README.md`, `phase-b2.md` (status Closed), `phase-c.md` (status banner updated to the verified opening state, retaining the source-bound handoff), `README.md` and `CLAUDE.md` status sentences are updated; ADR-0040 gets an append-only closing revision note; unfinished polish tasks are listed as carry-forwards.
- [x] Every task in `docs/analysis/tasks/phase-b2/` — including any opened after 2026-10-11 — is `Done` or recorded as a carry-forward; comparing `ls docs/analysis/tasks/phase-b2/T-*.md` with the index and with this task's Dependencies shows no open task outside that set.
- [x] Retain the confirmed merge evidence and record explicit completion authorization before marking the phase `Done`.

## Out of scope

- Opening Phase C milestones or moving C tasks beyond Draft (that follows this task). Planning Drafts are permitted by ADR-0040: [T-074](T-074-phase-c-readiness-sweep.md) and the [preflight](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) prepare T-077–T-085 without changing the closure gate.
- Runtime changes outside confirmed correctness and integration findings in the final Phase B.2 verification.

## Approach

Under ADR-0045, prepare the integrated candidate once every dependency has reached `Done`, passed both reviewed-execution rounds and its gates, or has a justified carry-forward disposition that its own contract permits. Keep merge attribution, first-main evidence, live pointer restoration and `Done` open until the maintainer has merged, the merged source has been verified and completion is authorized. Build the verification report incrementally from each task's review history — the per-task "re-verified against the live tree" notes required by ADR-0040 rule 5 are its source. Use the [`conduct-review`](../../../../.agents/skills/conduct-review/SKILL.md) skill for the business, security and performance artefacts so they land in the right folders with the right shape.

## Definition of done

- [x] Pre-merge criteria checked and the 141 report rows match the track totals.
- [x] T-075 is `In Review` and [`current.md`](../../../roadmap/current.md) identifies the reviewed candidate.
- [x] Complete the integration criteria and record the maintainer's authorization of `Done`. Record the historical exception to the [linear merge rule](../../../standards/commit-style.md#merging-strategy). The expected squash did not occur.

## Design notes

- The two optional tasks may close as carry-forwards: T-036 (arm64 host check) and T-056 (docs-consistency automation). Recording them is mandatory; completing them is not.
- For decision-bearing tasks (T-035, T-039, T-040, T-065, T-067, T-073), an evidenced deferral satisfies phase-exit accounting only where that task explicitly permits it. A decision to implement requires the remaining implementation/verification criteria; a recorded "yes" alone does not complete the task. Neither route authorises an agent to mark it `Done` (ADR-0040 rule 3).
- The last dependency group passed both rounds under ADR-0045. The completed package reaches In Review after the two integrated review rounds. Merge attribution, first-main hosted evidence and the Done records belong to the post-merge update.

## Carry-forwards

- [T-073](T-073-console-write-copy-path-performance-decision.md) removed the duplicate console chunk probe. Generic translation caching stays open until the first production syscall carrying a real, non-console buffer. Its [controlled QEMU measurement](../../reviews/performance-optimization-reviews/2026-12-12-phase-b2-user-copy.md) puts the largest two-page read under 3 µs in both profiles. The future design must preserve full-range rejection and live page validation while deciding how to bound or store translations.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-10-11 | Claude (AI agent) | opened under ADR-0040; status Draft |
| 2026-10-11 | Codex (AI agent) | Preflight clarified decision-only exit accounting versus chosen implementation acceptance; no closure/status promotion. |
| 2026-12-12 | Delegated closure plan | Prepare the full pre-merge packet. Preserve prior PR attribution separately. Validate the final raw serial trace and fault classes, audit counts, architecture source markers and all known carry-forwards. |
| 2026-12-12 | Independent code and security, first-round and targeted source reviewers | Verified the initial packet, exact Miri requirement and trial archive, then repaired the synchronous FP/SIMD gap in `24b3a74` under ADR-0048. Simulation rows 1/2/4 map to UNSAFE-2026-0029, linked SVC checks and both console paths. Row 3 maps to that audit entry plus UNSAFE-2026-0014, the scheduler source and ordinary exit smoke. |
| 2026-12-12 | Independent code and security, fresh second round | Reviewed `99d0595`, verified full linked checker `619fcff` and IRQ contract correction `77d8f3c`. Recovered the archive and reproduced stack bounds. The local candidate is In Review with no unresolved verified finding. [Code](../../reviews/code-reviews/2026-12-12-phase-b2-step12.md), [security](../../reviews/security-reviews/2026-12-12-phase-b2-step12.md). |

### Paired performance comparison

Use `400dec0`, immediately before the B.2 kickoff, and the final reviewed executable source on the same host. Compare ordinary boot using the current timing harness and matching userland and BSP profiles. Equivalent development builds both enable the console. Default release builds both reject it. Measure the existing trusted perf-bench SVC loop separately. An identical timing-only observer in disposable archives measures accepted and rejected ordinary console dispatcher calls without changing the executable candidate or its authorization checks. The expected boot and SVC costs are of the same order, with emulator variation. The earlier measured elimination of repeat console probes should remain visible for the existing T-073 workloads. Keep instruction-clock controls and wall time distinct.

### Phase C handoff clarification — 2026-12-12

The maintainer-requested preflight creates [nine Draft planning contracts](../phase-c/README.md), not a C implementation opening. After this task's actual merge, first-main evidence and explicit completion authorization, T-077 refreshes the one-core baseline on that verified source and obtains the C1 design decision. Ordinary dependency completion then applies to C; ADR-0045's B.2-only exception is not inherited. Preserve any authorized T-067 exposure-bound disposition and its remaining real-EL0 verification obligation in the handoff. This clarification changes no checked criterion, evidence result or B.2 task status.

### Completion — 2026-12-12

The maintainer authorized completion after [PR 50 integration and verification](../../reports/2026-12-12-pr50-merged-source.md) at `ad62fca`. The actual two-parent merge has no squash trailers. Preserve that one-time departure from the intended merge form and the constituent review commits.
