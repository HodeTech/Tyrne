# Guides

Task-oriented walkthroughs for contributors and users of Tyrne. Guides answer “how do I do X?” with prerequisites, steps and verification, linking architecture/ADRs for background.

## Status

Tyrne is pre-alpha. Phases B and B.2 are complete. [Phase C](../roadmap/phases/phase-c.md) closed on QEMU. [Phase D](../roadmap/phases/phase-d.md) is in planning. QEMU boots the cooperative IPC demo and the first EL0 task today. The available-guide inventory below contains all five substantive guide files; this README is their index, not a sixth guide.

## Available guides

| Guide | Audience | Status |
|-------|----------|--------|
| [run-under-qemu.md](run-under-qemu.md) | Build and boot the reference QEMU BSP. | Accepted guide; T-033 refresh merged in PR #48. |
| [ci.md](ci.md) | Understand pipeline jobs and their gates. | Accepted (2026-04-23, R6); Track B.2-1 refresh merged in PR #48. |
| [two-task-demo.md](two-task-demo.md) | Run and interpret the capability-checked IPC demo with EL0 interleaving. | Available. T-050 completed 2026-10-16. |
| [first-userspace.md](first-userspace.md) | Build and inspect hello's EL0 entry, console return and exit. | Available. T-050 completed 2026-10-16. |
| [review-evidence.md](review-evidence.md) | Recover exact archived evidence/original source and verify its integrity. | Available; Migration both fresh rounds complete; prevention/final publication verification remains. |

## Planned topics

[D7](../roadmap/phases/phase-d.md#milestone-d7--sd-card-boot) owns `boot-pi4.md`, [E1](../roadmap/phases/phase-e.md#milestone-e1--userspace-driver-template) owns `write-a-driver.md` and [F4](../roadmap/phases/phase-f.md#milestone-f4--first-smart-home-device) owns `first-smart-home-device.md`. These guides await the corresponding tested workflows. The [first boot plan](../roadmap/execution.md#read-the-first-boot) describes the expected observations.

Other possible topics include toolchain setup, debugging, porting and writing ADRs. Use the [procedure library](../../.agents/skills/README.md) for existing workflows.

## Conventions

- Every task guide has Goal, Prerequisites, numbered Steps, Verifying it worked, Troubleshooting and References.
- Commands use fenced `sh` blocks; output uses separate `text` blocks.
- Paths and output are verbatim; placeholders use `<angle-brackets>`.
- Status records distinguish availability, implementation review and maintainer acceptance.
