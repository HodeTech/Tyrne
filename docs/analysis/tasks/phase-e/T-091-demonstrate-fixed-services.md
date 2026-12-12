# T-091 — Demonstrate a fixed EL0 service exchange

- **Phase:** E
- **Milestone:** E0
- **Status:** Draft
- **Created:** 2026-12-13
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-090](T-090-decide-fixed-services.md)
- **Informs:** [E1 driver template](../../../roadmap/phases/phase-e.md#milestone-e1--userspace-driver-template)
- **ADRs required:** [ADR-E0-fixed-services](../../../roadmap/phases/phase-e.md#adr-e0-fixed-services) and all resulting interface decisions must be Accepted before implementation

---

## User story

As an operator, I want to observe a real client obtaining a reply from a separate service and know when it failed.

## Context

The ordinary demo has a fixed hello task. The new scenario must demonstrate actual communication between distinct userspace tasks.

## Acceptance criteria

- [ ] Build the declared trusted images separately, verify profile and embedding identity, apply only the planned grants and preserve the ordinary demo.
- [ ] Demonstrate initialization, readiness, a request and a checked reply between distinct EL0 address spaces on QEMU in debug and release.
- [ ] Exercise early, denied, unavailable and exhausted cases in separate runs. Check deadlines, resource bounds, defined outcomes and absence of unintended state changes.
- [ ] Discharge every simulation row through named tests or audit entries and record the mapping. Repeat the applicable real EL0 and BSP rejection evidence before accepting expanded authority, buffers or trust.
- [ ] Publish a reproducible view of the result with identifiers, counts, time source, working-set and capacity observations. Compare measured use against the E0 demonstration budget. Identify changes to the full composition estimate and preserve inputs for the Pi replay.

## Out of scope

An interactive shell, dynamic image discovery, automatic recovery, production logging and physical device authority.

## Approach

Implement the smallest accepted composition. Observe guest state independently from formatted console output. Compare against the unchanged ordinary guest on the same host.

## Definition of done

- [ ] Run format, lint, host and target checks and the applicable ordinary QEMU regressions. Document new unsafe operations and obtain implementation and separate security reviews.
- [ ] Prepare [milestone evidence](../../reviews/business-reviews/master-plan.md#acceptance-criteria), including the reference trace, event count and separate target results. Record any outstanding observations. Finalize the review at milestone closure.
- [ ] Update task, phase and live pointers as applicable. Run documentation checks and follow [commit style](../../../standards/commit-style.md). Record the reviewed source and move to In Review pending maintainer approval.

## Design notes

The first service scenario may stop on a defined terminal condition. It must never report recovery unless the guest actually recovered.

## References

- [Milestone order](../../../decisions/0058-hardware-and-service-milestones.md)
- [EL0 exposure gates](../../../roadmap/phases/phase-c.md#execution-order-and-exposure-gates)

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-13 | Codex | Opened as Draft during roadmap preparation. No implementation or acceptance is implied. |
| 2026-12-13 | Codex | Refined the evidence handoff after the device readiness review. Draft scope only. |
