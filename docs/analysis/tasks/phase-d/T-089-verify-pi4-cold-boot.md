# T-089 — Verify a reproducible Pi 4 cold boot

- **Phase:** D
- **Milestone:** D7
- **Status:** Draft
- **Created:** 2026-12-13
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-088](T-088-enable-pi4-serial-output.md)
- **Informs:** [D2](../../../roadmap/phases/phase-d.md#milestone-d2--gic-400-implementation) and the integrated D8 replay
- **ADRs required:** [ADR-D1-pi4-boot-flow](../../../roadmap/phases/phase-d.md#adr-d1-pi4-boot-flow) and [ADR-D3-pi4-console](../../../roadmap/phases/phase-d.md#adr-d3-pi4-console)

---

## User story

As the operator, I want to reproduce a known image on a specific board and distinguish its serial trace from a stale capture.

## Context

This is the first physical evidence gate. A missing board or incompatible firmware is an explicit blocker for this task.

## Acceptance criteria

- [ ] Produce deterministic staging instructions and a non-destructive staging and run helper with documented board diagnostics. Record the source, tools, features, linker checks, image conversion, manifest and read-back comparison.
- [ ] Publish `docs/guides/boot-pi4.md` with the actual board, prerequisites, safe equipment checks, terminal settings, trace interpretation and restoration procedure. Keep proprietary material outside Tyrne artifacts.
- [ ] Capture at least two independent cold starts of the same build on the named board within a predeclared timeout. Verify the marker order and identity.
- [ ] Repeat with a distinguishable control build. Reject stale, incomplete and out-of-order traces. Restore the selected image and reproduce from the guide.
- [ ] Retain all outcomes, raw evidence references and mismatches. Report only the observed scope and list outstanding hardware checks.

## Out of scope

Automated physical disk writes, firmware redistribution, interactive commands, timer qualification and D8 parity.

## Approach

Start with a staging directory and spare media. Separate media and capture checks from board diagnosis. Verify restoration before leaving the bench.

## Definition of done

- [ ] Verify the guide from a clean export, test packaging and capture controls, run affected host and virtual regressions and obtain the applicable independent reviews.
- [ ] Prepare [milestone evidence](../../reviews/business-reviews/master-plan.md#acceptance-criteria), including the reference trace, event count and separate target results. Record any outstanding observations. Finalize the review at milestone closure.
- [ ] Update task, phase and live pointers as applicable. Run documentation checks and follow [commit style](../../../standards/commit-style.md). Record the reviewed source and move to In Review pending maintainer approval.

## Design notes

A terminal going quiet after the last line is expected. A missing line makes the result inconclusive or failed.

## References

- [Milestone order](../../../decisions/0058-hardware-and-service-milestones.md)
- [Physical run procedure](../../../roadmap/execution.md#prepare-and-run-d7)

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-13 | Codex | Opened as Draft during roadmap preparation. No implementation or acceptance is implied. |
