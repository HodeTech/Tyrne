# T-067 — Verify EL0 boundary checks and smoke evidence

- **Phase:** B.2
- **Milestone:** Track B.2-4
- **Status:** In Progress
- **Created:** 2026-10-11
- **Author:** Claude (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-034](T-034-ci-qemu-smoke-job.md), [T-037](T-037-userland-bare-metal-cfg-gate.md), [T-065](T-065-debug-console-feature-flag.md), [T-066](T-066-bsp-syscall-context-extraction.md)
- **Informs:** [T-075](T-075-phase-b2-closure.md)
- **ADRs required:** none

## User story

As a maintainer of the EL0 boundary, I want positive guest integration evidence and a required check that the existing defensive tests execute, so a failed guest trace or a skipped rejection test is visible in CI.

## Context

The original [Phase B.2 item](../../../roadmap/phases/phase-b2.md) asked for an additional guest targeting the syscall trust boundary. The [delivery preflight](../../reports/2026-12-12-phase-b2-remaining-preflight-and-plan.md) assigns rejection evidence to intact host tests. Ordinary QEMU runs verify the hardware trap, actual bound task, successful console read, feature-disabled operation and task exit. The smoke parser is checked with synthetic missing, misleading and fault-marker traces. The existing hello remains the sole ordinary userspace image.

## Acceptance criteria

- [ ] A named host check requires the existing dispatch out-of-window, supervisor-only and later-unmapped console fixtures, and the existing stale IPC handle fixture, to execute and pass with the console feature enabled. The console cases check typed rejection and empty output. Record their exact names and authoritative status sources.
- [ ] Smoke requires the exact serial markers in execution order. The harness rejects missing, misleading and out-of-order markers and panic or CPU-fault traces with the feature in either state. Synthetic fixture output is distinguished from live guest evidence.
- [ ] The required CI lanes run the host check, synthetic fixture checks and ordinary guest smoke. The two matching QEMU builds verify exit/completion and feature-appropriate console behavior. Record the two EL0 SVCs per guest from the timer-independent interrupt log.
- [ ] Both normal hello files match their respective T-065 digests. [ADR-0039](../../../decisions/0039-userland-build-pipeline.md) continues to govern the build. The relevant guides explain the different coverage provided by the host, synthetic and live checks.
- [ ] Code and security review verify the boundary and check wiring. Runtime rejection evidence for the three fabricated invalid shapes is host-side. The QEMU result covers the normal task and actual trap and table walk.

## Out of scope

- Changes to syscall authorization, permission checks or status encodings.
- A second userspace image, new raw syscall shims and deliberate alteration of guards.
- Surfacing task exit codes or AC status to userspace.

## Definition of done

- [ ] Feature-enabled host and release guards pass with all expected names.
- [ ] ShellCheck, actionlint and the documentation consistency check pass.
- [ ] Synthetic smoke and matching ordinary QEMU variants pass.
- [ ] The review history records both review rounds and the commit carries the security review trailer.
- [ ] Task and roadmap are synchronized at In Review.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-10-11 | Claude (AI agent) | opened under ADR-0040; status Draft |
| 2026-12-12 | Delegated design decision | Use intact host rejection cases, ordinary guest integration and synthetic trace negatives. Preserve the image pipeline. |
