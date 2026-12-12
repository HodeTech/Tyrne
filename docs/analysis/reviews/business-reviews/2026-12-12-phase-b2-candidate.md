# Business review 2026-12-12 — Phase B.2 integration candidate

- **Trigger:** Pre-merge phase verification under ADR-0045.
- **Scope:** Phase B.2 from the pre-bridge baseline through executable candidate `24b3a74b99276d485b191fcd90781b3663709d9c`.
- **Period:** 2026-10-11 → 2026-12-12 (Europe/Istanbul).
- **Participants:** Codex, with two independent code and security review rounds per step. Maintainer PR review follows candidate handoff.

## What landed

- CI enforcement and documentation restoration are already integrated through PR #48 and PR #49. Their 20 Done tasks retain actual merge and first-main provenance.
- The [verification packet](../../reports/2026-12-12-phase-b2-verification.md#opening-plan-reconciliation) accounts for 141 opening items and links each owning task to its reviewed commits. The current delivery adds 27 locally implemented or verified candidate records, including the T-076 v1 audit/comment cleanup admitted by the readiness decision.
- [ADR-0045](../../../decisions/0045-phase-b2-reviewed-delivery.md) defines the reviewed dependency and pre-merge boundary. [ADR-0046](../../../decisions/0046-compile-time-assembly-layout-checks.md) fixes assembly/Rust layout verification. [ADR-0047](../../../decisions/0047-frame-provider-ownership-contract.md) assigns frame and MMU obligations. [ADR-0048](../../../decisions/0048-svc-fp-state-preservation.md) records the synchronous FP/SIMD repair found in integrated review. All four are Accepted. Existing UART, syscall, memory and arena decisions have additive notes where the delivered behavior needs them.
- All nine architecture chapters have source-bound freshness markers. The four review-family indices identify the step reviews and candidate packet. The [security](../security-reviews/2026-12-12-phase-b2-candidate.md) and [performance](../performance-optimization-reviews/2026-12-12-phase-b2-candidate.md) legs report their own evidence scope.

The following is the complete serial trace from the debug diagnostic candidate on QEMU 11.1.1, one core. QEMU's `-d int,unimp,guest_errors` stream was written to a separate file. Its events comprised two EL0-origin SVCs, one pre-existing disabled-UART diagnostic, zero other exceptions and zero unimplemented operations. The other three ordinary variants reported the same event counts.

```text
tyrne: hello from kernel_main
tyrne: mmu activated
tyrne: high-half active
tyrne: pmm initialized (32592 frames available; 176 reserved)
tyrne: address-space-arena ready (1 / 8 slots used; bootstrap AS root = 0x4009a000)
tyrne: timer ready (62500000 Hz, resolution 16 ns)
tyrne: starting cooperative scheduler
tyrne: task B — waiting for IPC
tyrne: task A -- sending IPC
hello from userspace
tyrne: userspace task exited
tyrne: task B — received IPC (label=0xaaaa); replying
tyrne: task A — received reply (label=0xbbbb); done
tyrne: all tasks complete
tyrne: boot-to-end elapsed = 5254000 ns
```

## What changed in the plan

- The [ADR-0040 scope checkpoint](../../reports/2026-12-12-phase-b2-remaining-preflight-and-plan.md#scope-checkpoint) ran after the high-severity correctness group. Local gates and both review rounds supported keeping the full B.2 scope. Phase C and D remain gated.
- T-067 uses intact host rejection cases, ordinary guest integration and synthetic smoke-parser evidence. T-068 adds a public drain-and-reuse sequence with the existing private assertion fixture. Both decisions retain the actual test boundaries in the task records.
- T-073 implements measured console reuse and carries forward generic translation caching at a defined caller trigger. T-074 pulls forward two v1 documentation items as T-076. Actual secondary-core ownership and IRQ delivery remain with the C milestones.
- ADR-0045 permits an In Review task with recorded local checks and both fresh rounds to supply a dependency inside this single candidate. Hosted verification, merge attribution and closure remain after review.

## What we learned

The earlier documentation backlog accumulated because scope had grown faster than executable verification. The checkpoint forced an explicit test and verdict after the high-risk fixes. Grouping tightly related changes made the reviewer focus small enough to verify a compiled boundary before dependent work. That caught an ABI clobber, exact authority order, root and frame lifetime questions, and later documentation drift in their owning steps.

Observed performance depended on what the harness timed. Normal serial output includes UART and host I/O, while the T-073 controlled sink isolates capability, copy and dispatch work. Separate guest instruction-clock controls exposed changes in measurement-loop inlining and gave a stable cross-check. For each timing comparison the built ELF's source identity matters independently of the harness checkout's own version.

Publication was a separate operation for both historical tracks. The integrated ELF check exposed a pre-existing SIMD preservation gap beyond the scalar hello traces. The fix preserves full synchronous state, while C3 retains the separate asynchronous gate. The local matrix verifies executable behavior and versioned gate wiring. Only the actual PR and merged-main jobs can verify the hosted outcome for those revisions.

## Adjustments

- [x] Keep the seven-job and six-required-context distinction visible in the candidate packet. Preserve the boot trace and fault event counts before proposing Done.
- [x] Route the Phase C ownership, backing, timer IRQ and stack checks through [the readiness index](../../../roadmap/phases/phase-c.md#phase-c-readiness-index).
- [ ] Reopen the measured generic translation-cache decision before a production non-console buffer syscall enters review. [T-073](../../tasks/phase-b2/T-073-console-write-copy-path-performance-decision.md)
- [ ] Add the actual PR, exact hosted job results and first merged-main evidence after integration. Perform the authorized task status and live phase-pointer update in the same closure bookkeeping batch.

## Next

- Active phase: B.2.
- Active milestone: Integrated candidate and maintainer PR review.
- Active task: T-075, awaiting the integration and authorized completion gates.
- Next review trigger: Actual publication-revision hosted checks and maintainer approval, followed by merged-main evidence.
