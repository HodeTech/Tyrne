# 0058 — Hardware and service milestones

- **Status:** Proposed
- **Date:** 2026-12-13
- **Deciders:** @cemililik (requested roadmap revision, drafted by Codex)

## Context

The [strategic review](../analysis/reviews/business-reviews/2026-12-13-roadmap-preparation.md) found two long feedback delays after Phase C. The Pi 4 plan placed first physical output near the end of its numbered list despite needing only a bootable image and console. Even a fixed userspace service experiment then waited for full multicore parity. Farther out, the plan allowed a real home installation to precede demonstrated recovery.

The project has one primary development target, QEMU `virt`, and one next hardware target, Pi 4. A solo maintainer needs one selected milestone at a time, useful alternatives when equipment is unavailable and unambiguous evidence for each claim.

## Decision drivers

- Distinguish build, first observable reset, useful software and repeatable hardware parity.
- Make service progress possible during procurement or board diagnosis without bypassing the fixed workload limits.
- Preserve one release standard, the existing support tiers, all published IDs and the mandatory B.2 edges.
- Avoid a circular dependency between field experience and the prerequisites for collecting it.

## Considered options

1. **A. Finish the port first.** Keep numeric D order and make D8 a prerequisite of every E activity.
2. **B. Build the service stack first.** Postpone physical work until a useful QEMU appliance exists.
3. **C. Shorten the first board experiment and allow bounded overlap.** Separate physical and software evidence, then require both before device integration.

## Decision outcome

Choose **C**. Under [ADR-0013](0013-roadmap-and-planning.md), replace these roadmap statements at `d464072`. All existing phases, mandatory exit results and Accepted decisions remain in force.

| Earlier section | Change |
|---|---|
| [Dependency sketch](../roadmap/phases/README.md#dependency-sketch) and [D closure](../roadmap/phases/phase-d.md#phase-d-closure) | Replace the blanket D → E dependency with the split below. |
| [D4](../roadmap/phases/phase-d.md#milestone-d4--arm-generic-timer-on-pi-4) and [D7](../roadmap/phases/phase-d.md#milestone-d7--sd-card-boot) | Remove the D7 timer expectation. D7 now precedes D4, with integrated timer evidence at D8. |
| [D firmware disposition](../roadmap/phases/phase-d.md#resolved) | Withdraw the inferred permission to bundle closed firmware. Keep it outside Tyrne outputs. D1 must establish a compliant path under [P7](../standards/architectural-principles.md#p7--no-proprietary-blobs) before claiming support. |
| [E scope](../roadmap/phases/phase-e.md) | Introduce E0, the fixed QEMU service contract and demonstration. Separate early service qualification from real device integration. |
| [F4 and F5](../roadmap/phases/phase-f.md) and [G scope](../roadmap/phases/phase-g.md) | Remove the assumption of an installed F4 device for F5. Bring required protections forward. |
| [J timing and hooks](../roadmap/phases/phase-j.md#prerequisites-and-hooks) | Make readiness specific to each optional feature. Preserve all four planned hooks. |

Eligibility permits selecting work at a review. Only [current focus](../roadmap/current.md) records the actual selection.

1. **First observation.** D1 settles the entry contract and builds a parked ELF. Prefer D3 bounded serial output next, then D7 a reproducible physical cold boot. Continue through D2 interrupts, D4 timer, D6 boot data, D5 translation and D8 parity. Host preparation can proceed during a board delay. D7 and later physical verdicts require the board. D8 independently repeats A6, B6 and all of C1–C5 against the [integrated baseline](../analysis/reports/2026-12-12-pr51-merged-source.md#hardware-handoff).
2. **Software.** After D1 review and C closure, E0 can establish a fixed service contract and demonstration on `virt`. E1 can use a modeled interface with explicit grants. E2 needs bounded logging and E3 requires a real supervised restart on the guest after the lifetime and reclaim decisions. A scripted transcript cannot clear those gates. Physical device authority waits for integration. If physical facts or an unresolved platform compliance question block D1, a recorded planning review may select E0 against C alone. This exception shifts no hardware criterion. Without a compliant configuration, stop the dependent board work and review platform viability before resuming. Prefer the short D7 experiment when its inputs are ready. Record the resume condition for any interrupted work. D8 has no dependency on E.
3. **Join.** D8 and E0–E3 are both required before E4–E6 device integration. Repeat the early software contract on Pi 4 at the join. A board service failure holds integration open even if D8 passed. E6 owns the wired board transport. Demonstrate a two-way exchange and link recovery on the target in an isolated lab before connected F trials.
4. **Deployment.** After E, use F lab work and G deployment preparation together. Decide the F3 protocol offline. Require a preliminary G5 assessment, reviewed G2 primitives, the protected channel selected for F3 (G3 when applicable) and any relied-on G1 evidence before a connected trial. Rehearse verified activation and recovery (F5) on the target configuration in the lab before the F4 field run. F4 assembly can precede F5. G5 closes with the field results. Neither the final G5 review nor the independent proof pilot is a prerequisite for collecting those results.
5. **Expansion.** H can start after D8, with the tested E service subset required on each port before credit. I waits for F, G and H. J remains optional after E and G, with explicit opt-in and only the hooks each use case actually needs. No earlier phase depends on J.

### Simulation

Not applicable. This decision governs planning order.

### Dependency chain

- [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md) cleared the shared gate for C and D under [ADR-0040](0040-phase-b2-consolidation-bridge.md).
- [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md) established the exact comparison source and its fixed-workload limits.
- [T-086](../analysis/tasks/phase-d/T-086-decide-pi4-boot-flow.md) and [T-087](../analysis/tasks/phase-d/T-087-scaffold-pi4-bsp.md) identify the first decision and implementation boundary. Both are Draft. Their completion gates the normal branch point.
- Activation requires separate Acceptance after review and consistent [phase plans](../roadmap/phases/README.md), [task indexes](../analysis/tasks/README.md) and [live selection](../roadmap/current.md). Until then, keep D1 selected and do not start dependent work.

The decision changes milestone eligibility only. It creates no runtime interface, new tool, purchase, publication permission, platform support claim or task approval.

## Consequences

### Positive

- A minimal serial capture narrows board diagnosis before memory and interrupt work accumulate.
- A fixed service graph exposes bootstrap and observation needs while hardware work can pause.
- The F4 field run requires a successful F5 rehearsal on the target configuration.

### Negative

- Switching work costs attention. Select one milestone, keep a resume note and reassess at its review.
- A model and the board can diverge. Repeat early contracts on the board and block the join on discrepancies.
- Recovery and protected transport can delay a field trial. Keep a useful disconnected demonstration and report the outstanding gates.

### Neutral

- Execution order differs from numeric sorting. The [phase index](../roadmap/phases/README.md) owns the dependency view.
- Priority within eligible work may change without renumbering or changing exit criteria.

## Pros and cons of the options

### Option A

- One integration environment and few context switches.
- Firmware mistakes surface late and board access controls unrelated software progress.

### Option B

- Fast repeatable service iterations and an earlier interactive demo.
- Hardware assumptions accumulate across multiple abstractions before the first physical check.

### Option C

- Early evidence for both portability and utility with a single integration checkpoint.
- Requires maintaining separate evidence and repeating the service scenario at the join.

## References

- [Target platforms](0004-target-platforms.md) and [optional AI stance](0015-ai-integration-stance.md).
- [QEMU virt](https://www.qemu.org/docs/master/system/arm/virt.html) and [emulated Pi boards](https://www.qemu.org/docs/master/system/arm/raspi.html).
- [Firmware update architecture](https://www.rfc-editor.org/rfc/rfc9019.html).
