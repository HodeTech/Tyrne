# T-090 — Decide the fixed userspace service contract

- **Phase:** E
- **Milestone:** E0
- **Status:** Draft
- **Created:** 2026-12-13
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-085](../phase-c/T-085-verify-phase-c-integration.md) and the selection condition below
- **Informs:** [T-091](T-091-demonstrate-fixed-services.md)
- **ADRs required:** [ADR-E0-fixed-services](../../../roadmap/phases/phase-e.md#adr-e0-fixed-services)

---

## User story

As a service author, I want a small explicit startup and messaging contract so that I can exercise real clients before the device stack exists.

## Context

Select after [T-087](../phase-d/T-087-scaffold-pi4-bsp.md) and D1 review, or record the blocked-D1 exception under ADR-0058. Approval of the planning order does not approve new runtime authority.

## Acceptance criteria

- [ ] Record the selection path and compare a fixed manifest with alternatives. Define the client, service, bootstrap owner, images, addresses, initial grants, capacity and expected reply.
- [ ] Inventory exact ABI, loader, lifetime, binding and caller assumptions against the integrated C source. Classify each change and require its decision before implementation.
- [ ] Estimate the [full composition](../../../roadmap/phases/phase-e.md#size-the-whole-workload-early) alongside the small demonstration. Include bootstrap and peak restart costs. Name the owner of each missing runtime operation or budget decision.
- [ ] Specify readiness, unavailable or denied requests, queue limits, exhaustion and terminal behavior. Simulate the transitions and map each row to concrete T-091 checks and applicable audit obligations.
- [ ] Define a reproducible guest observation, time and memory budgets, release coverage and later board replay. Keep the ordinary QEMU image independent.
- [ ] File the decision, preserve the ledger identity, complete independent review and obtain Acceptance in a separate commit.

## Out of scope

Writing runtime code, new dynamic loading, general service restart, UART input and device drivers.

## Approach

Trace a single request and reply from bootstrap to completion. Check an unavailable peer before designing a happy path. Revisit all applicable C exposure gates.

## Definition of done

- [ ] Reconcile the design with the threat model, loader, resource accounting and fixed lifetime assumptions. Resolve material contradictions before Acceptance.
- [ ] Verify traceability to the dependent demonstration and review any expanded boundary separately.
- [ ] Update task, phase and live pointers as applicable. Run documentation checks and follow [commit style](../../../standards/commit-style.md). Record the reviewed source and move to In Review pending maintainer approval.

## Design notes

The ordinary D1 prerequisite is conditional so a documented platform blocker cannot turn into an implicit waiver or a permanent dependency cycle.

## References

- [Milestone order](../../../decisions/0058-hardware-and-service-milestones.md)
- [Service plan and evidence gates](../../../roadmap/phases/phase-e.md)

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-13 | Codex | Opened as Draft during roadmap preparation. No implementation or acceptance is implied. |
| 2026-12-13 | Codex | Refined the evidence handoff after the device readiness review. Draft scope only. |
