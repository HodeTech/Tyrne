# Code review 2026-12-12 — Phase C integration

- **Change:** [T-085](../../tasks/phase-c/T-085-verify-phase-c-integration.md) and cumulative C1–C5 interaction under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md). Original packet at `4cb5913`. Production source at `35bd4e6`. R2 tooling recheck at `41d1697`, with unchanged production code. The [verification report](../../reports/2026-12-12-phase-c-verification.md) identifies the clean executable source.
- **Reviewer:** integration_r1_code and integration_r1_evidence, followed by fresh integration_r2_code and integration_r2_evidence.
- **Risk class:** Security-sensitive. [Independent security verdict](../security-reviews/2026-12-12-phase-c-integration.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0007, 0023, 0042 and 0045](../../../audits/unsafe-log.md). No new unsafe operation in T-085.

## Correctness

R1 initially questioned the root-switch failure path in preemption and remote IPC. The common [park helper](../../../../bsp-qemu-virt/src/cpu.rs) already routed all active run images to the shared failure tail. New private controls passed before the production cleanup and on the final source. Both reviewers withdrew the finding after rechecking the callee and guest evidence. The C5-only duplicate check was removed.

R1 confirmed the counter text assumed instruction counting, which the runner never selected. The [standard](../../../standards/infrastructure.md#counter-caveat), report generator and test now agree. The original baseline preserves all samples with an appended correction. The isolated registration has no Debug output and its host equality check no longer formats private identities.

R2 identified a legal schedule under which CPU 0 could fail while its incoming probe was pending. At `41d1697` the private hook forces that ordering. The original observer failed on the resulting trace. The correction requires both probe sends, the opposite completion, the unacknowledged reverse probe, a source-exact stop and both owner acknowledgements. Normal transport still requires every qualification completion. The evidence distinguishes an issued, unacknowledged probe under masking from a direct register observation.

The boot harness inherited a core-count override which could silently include PSCI startup in a comparator. It now passes one CPU explicitly, records the count, labels the cached frequency correctly and tests a conflicting environment value. The [second round recheck](../../reports/2026-12-12-phase-c-verification.md#second-round-recheck) binds these checks to `41d1697`. Production code did not change after `35bd4e6`.

## Style

The named switch failure helper keeps the common park policy visible. Private stimuli remain in disposable builds. A single readback fixture supplies both stop tests, with no control feature or fault injection in production. The guest guide distinguishes a parked secondary from a scheduled owner.

## Test coverage

The [matrix](../../reports/2026-12-12-phase-c-verification.md#bounded-guest-evidence) binds ordinary smoke, exception events, linked state, QMP, timing controls and feature-specific outcomes separately. R1 verified the four new debug/release controls. The final runs include 54 preemption, 50 remote IPC and 56 combined memory guests. Host, Miri, coverage and the complete guest set were rerun on `35bd4e6`. The metadata timeout and unchanged-limit retry remain in the packet.

## Documentation

R1 reconciled the scheduler and cooperative bridge, retained backing on failed unmap, boot diagnostic exposure, the two scoped supersessions of ADR-0051 and the nine task states. [Business](../business-reviews/2026-12-12-phase-c-integration.md) and [performance](../performance-optimization-reviews/2026-12-12-phase-c-integration.md) preserve the decision and measurement history.

R2 independently reconciled the four earlier archives with the raw counts, stack bounds, boot trace and comparisons. The final record distinguishes initialization of the empty fallback before hello loading from publication of the dedicated table before registration. It also specifies the timestamp interval, inter-run variation and single-store lifetime.

## Integration

No external dependency, repository setting or hardware claim was added. Review the actual PR head and rerun affected checks on the integrated revision. D8 owns physical validation.

## Verdict

**Approve** the local Phase C integration scope. The maintainer retains PR review and completion authority.

## Second corrective review, 2026-12-12

The [review history and measurements](../../reports/2026-12-12-pr51-second-review.md) bind the production result to `ff81d4f5bcef4ec37104597507031d8abfa8c1ef`. The first round requested a fresh-root witness, parity for device mappings, counter checks for the benchmark, tighter control-flow checks and reliable observer cleanup. The second round required cancellation between fork and PID capture and complete assembly declaration coverage. Both sets of fixes were rechecked. Production and host now share the notification boundary after the transaction lock is released. The terminal setup path reads the admission phase without mask arithmetic. The approved actionlint scope covers workflow validation only.

Two fresh rounds reviewed the [host-only Miri correction](../../reports/2026-12-12-pr51-second-review.md#arm64-miri-fixture-follow-up) at `791fc79`. The held-lock probe remains single-shot and only a pre-operation admission failure can be retried.
