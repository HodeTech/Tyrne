# Business review 2026-12-13 — What can run at the start of Phase F?

- **Trigger:** Maintainer request to reassess all phases from the perspective of a home device operator.
- **Scope:** Feasibility and evidence at each handoff, especially E → F → G. No milestone closure.
- **Period:** From the [sequencing review and follow-through](2026-12-13-roadmap-preparation.md) through `0068cb58e6f43d087b02340db61bbe79042f6579` on 2026-12-13.
- **Participants:** Codex performed the five business review roles in sequence.

## What landed

- **Commits** — the preceding review already covers the planning series through `0068cb5`. There were no intervening commits. This review challenges its assumptions against the same source.
- **Decisions** — no subsequent ADR. [ADR-0058](../../../decisions/0058-hardware-and-service-milestones.md) already permits E services before D8 and requires the physical replay, selected G evidence and F5 recovery.
- **Tasks closed** — none since the previous review. D1 is selected. All six D and E drafts remain open.

**Verdict.** Entering F should mean that a developer can build a device on a tested Pi 4 service platform in a lab. A household cannot yet depend on it. Even successful F closure would establish a supervised pilot on one recorded configuration. Nothing in the current plan qualifies a consumer product, a fleet, a wireless deployment or a different class of board.

## What changed in the plan

Revisit the acceptance criteria within the existing phases. Keep their order, the earlier closure records and all [mandatory dependencies](../../../roadmap/phases/README.md#dependency-sketch). This is the milestone-level work allowed by [ADR-0013](../../../decisions/0013-roadmap-and-planning.md). Protocol, persistence, resource and recovery designs still need their own decisions when selected.

| Phase | Evidence to carry forward | What the next claim still needs |
|---|---|---|
| [A](../../../roadmap/phases/phase-a.md) | A cooperative request and reply | Check liveness with a slow or absent service and unrelated clients at E. |
| [B](../../../roadmap/phases/phase-b.md) | A separately built EL0 image exits | Demonstrate distinct live clients and services, their runtime calls and budgets at E0. |
| [B.2](../../../roadmap/phases/phase-b2.md) | Source-bound regression and review gates | Apply them to each combined candidate and new target. A green CI run cannot observe the installation. |
| [C](../../../roadmap/phases/phase-c.md) | Fixed workloads on QEMU | Revisit finite capacity, retention, stop and reuse before relying on continued progress after faults. |
| [D](../../../roadmap/phases/phase-d.md) | Physical parity would establish a specific board | Record which controller, storage, clock and recovery assumptions a device trial still needs. |
| [E](../../../roadmap/phases/phase-e.md) | A composed service stack | Require autonomous cold start, timed useful work and recovery on the same image without an attached developer. |
| [F](../../../roadmap/phases/phase-f.md) | Proposed lab integration and seven-day trial | Qualify enrollment, outage behavior, freshness, removal and a stop decision before installing. |
| [G](../../../roadmap/phases/phase-g.md) | Planned assurances span the pilot | Prove the selected installation's actual dependencies before use. Close G5 on field observations. |
| [H](../../../roadmap/phases/phase-h.md) | A common port scenario | A new port needs its own device qualification before reuse of any F claims. |
| [I](../../../roadmap/phases/phase-i.md) | Screen, input, sleep and wake | Confirm that stale state cannot appear current after resume. |
| [J](../../../roadmap/phases/phase-j.md) | Optional userspace features | Check the original workload under resource pressure and after removal. |

## What we learned

### A boot trace and a running service answer different questions

On macOS arm64 and QEMU 11.1.1, a clean export of `0068cb5` passed `cargo host-test` (461 passed, two ignored) and `tools/smoke.sh --release --int --timeout 8`. The ordinary guest reported one of eight address-space slots in use at bootstrap, then an EL0 exit and demo completion. No sensor, persistent service, protected hub or physical board ran.

The [kernel ABI](../../../../kernel/src/syscall/abi.rs) includes IPC and yield. The [current user library](../../../../userland/tyrne-user/src/lib.rs) wraps console output and exit. The plan must account for how the service actually waits for work, receives a timed wake, reports a failure and restarts. A timer interrupt demonstration does not provide a userspace deadline API.

### A plausible service layout already consumes the illustrative budget

Consider seven independently isolated roles. A supervisor, logger, storage driver, filesystem, NIC driver, network service and sample client use seven address spaces if each has its own. Adding the [bootstrap slot](../../../../bsp-qemu-virt/src/main.rs) gives **8 of 8** in the [current arena](../../../../kernel/src/mm/address_space.rs). A separate sensor task would require a ninth. The [task arena](../../../../kernel/src/obj/mod.rs) having 16 slots does not change that arithmetic.

This is a sizing example, not the selected layout or a measured limit for a future board. A reviewed design might change allocation or composition. It must include the peak during restart, failed start and update, and account for any changed isolation. [Loader rollback](../../../architecture/task-loader.md) today cannot establish sustainable repeated creation.

### A week of uptime can hide a failed device

A hub may keep showing the last value while sampling has stopped. For example, [Home Assistant's MQTT sensor](https://www.home-assistant.io/integrations/sensor.mqtt/) can replay a retained value on restart and has no automatic expiry by default. A [Matter integration](https://www.home-assistant.io/integrations/matter/) can require IPv6 multicast on the actual local network. These examples explain why a TCP handshake and a device heartbeat are insufficient. Neither selects the maintainer's hub or protocol.

The [NIST IoT capability catalog](https://pages.nist.gov/IoT-Device-Cybersecurity-Requirement-Catalogs/) informed the checks for device identity, configuration, restricted interfaces, data handling, updates and visible health. [RFC 9019](https://www.rfc-editor.org/rfc/rfc9019.html) motivates testing recovery. The roadmap uses these as design references and makes no conformance claim.

## Adjustments

- [ ] At E0, budget the combined workload before fixing an interface. At E closure, prove a headless, periodic service workload on both targets.
- [ ] At F planning, define the pilot's limits and disqualifying outcomes. Require a bench rehearsal with working removal and operator recovery before installation.
- [ ] At each connected or update gate, tie the required G evidence to the actual target and chosen protocol. Repeat affected checks on change.
- [ ] At each later port or feature, state what must be reproduced before extending a device claim. Update the navigation and public scope.

### Follow-through after the review — 2026-12-13

`8d7043d` incorporated the four adjustments into the plan, the D1 and E0 drafts and the [README](../../../../README.md#roadmap). The checkboxes track future execution. The [pilot criteria](../../../roadmap/phases/phase-f.md) and the [operator decision table](../../../roadmap/execution.md#decide-where-the-device-can-run) describe a proposed experiment. No board, hub, protocol or update design has been qualified.

Two fresh reviewers per pass examined the cumulative documentation from `0068cb5`. The passes covered phase dependencies, supporting source claims, operator experience and what each result permits.

| Pass | Reviewed through | Verified changes |
|---|---|---|
| 1 | `8d7043d` | `879453d` separates documented protocol support from lab interoperability, allows independent bench updates where applicable, and separates site setup from measurement. It also defines loss accounting and scopes future ports separately. |
| 2 | `879453d` | `bf3b41d` requires connection evidence for each networked update service and bounded automatic recovery when a valid candidate stalls before confirming health. The reviewer rechecked both changes. F5 observes local progress and the integrated F4 rehearsal verifies a fresh hub reading. |

**Consistency checks.** The 11 phase files retain all 63 milestone and track identifiers and 33 decision-purpose anchors. Closed A through C plans, including B.2, are unchanged. No task changed status. The four README diagrams rendered locally. The field window depends on both hub integration and update recovery, and supplies observations for the final G5 review.

**Local test record.** The host and QEMU outputs cited above are retained outside Git under `2026-12-13-device-readiness/0068cb5.tar.gz` in the maintainer's local review archive. SHA-256 `212bf6a71a5174cf341d4504ab4789d8b3599ffad3d7b6cbc47f5ee8f61651df`. A separate extraction passed the included checksum list and byte comparison with both logs. This is a local reader check on a single machine. The commands and source above allow a fresh run.

## Next

- **Active phase** — D, planning.
- **Milestone** — D1.
- **First task** — [T-086](../../tasks/phase-d/T-086-decide-pi4-boot-flow.md), Draft. No implementation is active.
- **Next review** — review the boot decision before the scaffold. Record unresolved device prerequisites at D1 and reconcile them at D8.
