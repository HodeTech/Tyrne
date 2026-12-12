# T-088 — Enable bounded Pi 4 serial output

- **Phase:** D
- **Milestone:** D3
- **Status:** Draft
- **Created:** 2026-12-13
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-087](T-087-scaffold-pi4-bsp.md)
- **Informs:** [T-089](T-089-verify-pi4-cold-boot.md)
- **ADRs required:** [ADR-D1-pi4-boot-flow](../../../roadmap/phases/phase-d.md#adr-d1-pi4-boot-flow) and [ADR-D3-pi4-console](../../../roadmap/phases/phase-d.md#adr-d3-pi4-console) must be Accepted before implementation

---

## User story

As a board developer, I want an identifiable, bounded reset trace so that I can tell which image reached the parked path.

## Context

D1 provides an inspectable ELF. The virtual UART setup does not establish board clocks, pins or controller ownership.

## Acceptance criteria

- [ ] File and review the console decision. Compare the candidate controllers, routing, clock source, pin ownership, supported adapter and terminal configuration against the D1 contract.
- [ ] Implement output through the HAL using only the approved early mapping. Specify a finite wait budget, truncation behavior and fallback when the transmitter stays busy.
- [ ] Emit a build identifier and ordered entry and pre-park markers without requiring allocation, interrupts, general DT parsing or an input channel.
- [ ] Test clock and divisor boundaries, partial writes, permanent busy and exact ordering with a host model. Check both linked profiles and document the expected transcript.
- [ ] Record any optional model result with its device limitations. Leave the physical verdict to D7.

## Out of scope

UART receive, shell, timer, general device access, physical boot qualification and release packaging.

## Approach

Review and accept the console choice first. Check pure calculations separately from hardware access. Keep the parked path reachable even after the output budget is exhausted.

## Definition of done

- [ ] Run format, lint, host and target checks and the applicable ordinary QEMU regressions. Document new unsafe operations and obtain implementation and separate security reviews.
- [ ] Prepare [milestone evidence](../../reviews/business-reviews/master-plan.md#acceptance-criteria), including the reference trace, event count and separate target results. Record any outstanding observations. Finalize the review at milestone closure.
- [ ] Update task, phase and live pointers as applicable. Run documentation checks and follow [commit style](../../../standards/commit-style.md). Record the reviewed source and move to In Review pending maintainer approval.

## Design notes

Choose an identifier that is known before the final artifact hash is computed. Bind it to that hash in a separate manifest.

## References

- [Milestone order](../../../decisions/0058-hardware-and-service-milestones.md)
- [Console contract](../../../decisions/0007-console-trait.md)

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-13 | Codex | Opened as Draft during roadmap preparation. No implementation or acceptance is implied. |
