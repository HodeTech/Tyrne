# T-067 — Verify EL0 boundary checks and smoke evidence

- **Phase:** B.2
- **Milestone:** Track B.2-4
- **Status:** Done
- **Created:** 2026-10-11
- **date_done:** 2026-12-12
- **Author:** Claude (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-034](T-034-ci-qemu-smoke-job.md), [T-037](T-037-userland-bare-metal-cfg-gate.md), [T-065](T-065-debug-console-feature-flag.md), [T-066](T-066-bsp-syscall-context-extraction.md)
- **Informs:** [T-075](T-075-phase-b2-closure.md)
- **ADRs required:** none

## User story

As a maintainer of the EL0 boundary, I want positive guest integration evidence and a required check that the existing defensive tests execute, so a failed guest trace or a skipped rejection test is visible in CI.

## Context

The original [Phase B.2 item](../../../roadmap/phases/phase-b2.md) asked for an additional guest targeting the syscall trust boundary. The [delivery preflight](../../reports/2026-12-12-phase-b2-remaining-preflight-and-plan.md) assigns rejection evidence to intact host tests. Ordinary QEMU runs verify the hardware trap, actual bound task, successful console read, feature-disabled operation and task exit. The smoke parser is checked with synthetic missing, misleading and fault-marker traces. The existing hello remains the sole ordinary userspace image.

## Outstanding integration evidence

The original opening item asked for out-of-window memory, supervisor-only page and stale-handle rejections through a real EL0 trap paired with the BSP MMU and dispatch. Those combined executions have no recorded result. The host checks below record rejection, the ordinary guest records real successful dispatch and feature-disabled decode, and the synthetic traces record parser behavior. The opening ledger therefore records partial coverage. On 2026-12-12 the maintainer approved deferring the combined evidence until before the first production EL0 capability, user-buffer or untrusted-image expansion. This task retains the obligation until an implementing task takes it. [Approved disposition](../../reports/2026-12-12-pr50-review-follow-up.md#t-067-approved-evidence-disposition)

## Acceptance criteria

- [x] A named host check requires the existing dispatch out-of-window, supervisor-only and later-unmapped console fixtures, and the existing stale IPC handle fixture, to execute and pass with the console feature enabled. The console cases check typed rejection and empty output. Record their exact names and authoritative status sources.
- [x] Smoke requires the exact serial markers in execution order. The harness rejects missing, misleading and out-of-order markers and panic or CPU-fault traces with the feature in either state. Synthetic fixture output is distinguished from live guest evidence.
- [x] The required CI lanes run the host check, synthetic fixture checks and ordinary guest smoke. The two matching QEMU builds verify exit/completion and feature-appropriate console behavior. Record the two EL0 SVCs per guest from the timer-independent interrupt log.
- [x] Both normal hello files match their respective T-065 digests. [ADR-0039](../../../decisions/0039-userland-build-pipeline.md) continues to govern the build. The relevant guides explain the different coverage provided by the host, synthetic and live checks.
- [x] Code and security review verify the boundary and check wiring. Runtime rejection evidence for the three fabricated invalid shapes is host-side. The QEMU result covers the normal task and actual trap and table walk.

## Out of scope

- Changes to syscall authorization, permission checks or status encodings.
- A second userspace image, new raw syscall shims and deliberate alteration of guards.
- Surfacing task exit codes or AC status to userspace.

## Definition of done

- [x] Feature-enabled host and release guards pass with all expected names.
- [x] ShellCheck, actionlint and the documentation consistency check pass.
- [x] Synthetic smoke and matching ordinary QEMU variants pass.
- [x] The review history records both security rounds. The historical record commit `ed3b393` has a separated security field that Git does not parse as a trailer. [PR #50 follow-up](../../reports/2026-12-12-pr50-review-follow-up.md) records the original reviewer and the squash-message trail.
- [x] Task and roadmap are synchronized at In Review.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-10-11 | Claude (AI agent) | opened under ADR-0040; status Draft |
| 2026-12-12 | Delegated design decision | Use intact host rejection cases, ordinary guest integration and synthetic trace negatives. Preserve the image pipeline. |
| 2026-12-12 | Implementing agent | `5dc666c` wires the exact host tests and ordered serial markers. The 52 synthetic traces, all four host checks and both default-off release guards passed. |
| 2026-12-12 | Independent code and security reviews | [Two code rounds](../../reviews/code-reviews/2026-12-12-phase-b2-step9.md) and [two security rounds](../../reviews/security-reviews/2026-12-12-phase-b2-step9.md) complete. Corrected source verified through `6551167`. |

### Local evidence

- The named guard ran `console_write_out_of_range_buffer_faults_without_output`, `console_write_cap_ok_but_non_user_page_emits_nothing`, `console_write_multipage_second_page_unmapped_emits_nothing` and `send_with_dropped_cap_handle_returns_stale_handle`. The kernel error enum supplies the typed fault or stale-handle outcome. The console fixtures capture submitted bytes and require an empty sink.
- All four ordinary QEMU guests built from `10ca6cf` delivered two EL0-origin SVCs and reached task exit followed by completion. The two console-enabled guests printed one exact greeting before exit. The two default-off guests printed zero greetings. The independent interrupt traces showed only the two SVC exceptions in each guest.
- The embedded artifacts match T-065. Debug retained 117 bytes and SHA-256 `05816ccb9be5caea862dbe3e0fc45fc2068ff06cd049f2dda3459492d0ef7d88`. Release retained 69 bytes and SHA-256 `b2fad7cb8f0f9269a712c0eceba9d12d1e54e1e157022583d56e5393add61a0c`.
- The host checks cover rejection shapes. The ordinary guests cover the real trap, ordinary mapped read and exit. The synthetic traces exercise parser diagnostics independently.

### Completion — 2026-12-12

The maintainer authorized completion after [PR 50 integration and verification](../../reports/2026-12-12-pr50-merged-source.md) at `ad62fca`. At B.2 closure the combined EL0 rejection obligation remained open under the approved first-exposure rule. See the subsequent T-082 discharge below. [T-082](../phase-c/T-082-enable-preemptive-scheduling.md) plans its discharge before expansion, or an earlier exposing task must take it.

## 2026-12-12 — Phase C guest evidence

[T-082](../phase-c/T-082-enable-preemptive-scheduling.md) discharged the combined exposure gate in four private cooperative guests. The [review and evidence](../../reviews/code-reviews/2026-12-12-phase-c-preempt.md) distinguish live typed responses, preserved transfer and output, feature-disabled decode, host checks and parser controls. The approved B.2 disposition above remains historical.
