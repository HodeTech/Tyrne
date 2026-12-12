# Business review 2026-12-13 — From the QEMU milestone to a working device

- **Trigger:** Maintainer request to reassess first hardware, useful software and the full roadmap.
- **Scope:** All ten phases and the B.2 bridge. Strategic review only. No milestone closes here.
- **Period:** [Phase C closure](2026-12-12-phase-c-closure.md) at `0798ee8` through `d464072`, reviewed on 2026-12-13.
- **Participants:** Codex covered chronicler, plan comparison, learning, adjustments and next work in sequence.

## What landed

- **Commits** — `d464072` on 2026-12-12, “docs(roadmap): align the D1 stack contract and ELF checks”, refined [T-086](../../tasks/phase-d/T-086-decide-pi4-boot-flow.md) and [T-087](../../tasks/phase-d/T-087-scaffold-pi4-bsp.md).
- **ADRs** — none since that closure. [Platform policy](../../../decisions/0004-target-platforms.md), [roadmap governance](../../../decisions/0013-roadmap-and-planning.md) and the [B.2 gate](../../../decisions/0040-phase-b2-consolidation-bridge.md) stand.
- **Tasks closed** — none in this interval. The starting inventory is 84 Done and two Draft. The [integrated source](../../reports/2026-12-12-pr51-merged-source.md) fixes the hardware comparison point and limits of the QEMU claims.

## What changed in the plan

The interval only clarified D1. No phase or milestone moved. The following assessment compares the starting plan (`git show d464072:docs/roadmap/phases/README.md` and its phase files) with the evidence. These are recommendations for the revision.

| Phase | What to preserve | What needs a decision or better evidence |
|---|---|---|
| A | [A6](2026-04-21-A6-completion.md) cooperative IPC | Reuse the observable exchange. The original MMU-off setup is historical. |
| B | [B6](2026-06-01-phase-b-closure.md) separately built EL0 program | Distinguish successful exit from optional debug output. A single fixed task says little about service recovery. |
| B.2 | [All six tracks](../../reports/2026-12-12-pr50-merged-source.md) and their gates | Carry source identity, tests and evidence controls onto each new target. Keep the original backlog dispositions. |
| C | C1–C5 on fixed QEMU workloads | Separate the ordinary demo from special qualification images. Reopen lifetime decisions before restart and DMA. |
| D | Full physical parity on a named Pi 4 | The numeric list placed D7 late. It explicitly needed D3 output. Isolate boot before adding interrupts, timer and memory. |
| E | Service stack and real devices | A board delay stalls even fixed userspace work. Bound that work separately and make device integration wait for D8. |
| F | Hub interaction and a seven-day run | Prove update and recovery on a spare device before relying on the installed one. Require a real board transport. |
| G | Measurement, TEE, crypto, protected transport, proof pilot and model revision | Bring deployment prerequisites forward. Preserve a final review with actual deployment feedback. |
| H | Three physical ports including an MMU-capable RISC-V board | The exit calls for an E subset that the individual milestones barely specify. Name and repeat it. |
| I | Interactive mobile demonstrator | Screen, input and battery observations need repeatable power transitions and a recovery path. |
| J | Optional userspace layer under [ADR-0015](../../../decisions/0015-ai-integration-stance.md) | Separate candidate hooks from delivered interfaces. Demonstrate that removal preserves ordinary use. |

## What we learned

### What the emulator can tell us

The [virt machine](https://www.qemu.org/docs/master/system/arm/virt.html) deliberately has its own platform. The [Raspberry Pi model](https://www.qemu.org/docs/master/system/arm/raspi.html) offers a second environment with its own device coverage. These are moving upstream manuals. Check each installed release before using a modeled device.

On macOS arm64 with QEMU 11.1.1, both probes below returned `prelaunch`, `running=false` and four CPU records. Each process exited successfully. Reproduce with `qemu-system-aarch64 -machine MACHINE -accel tcg -S -display none -serial null -monitor none -qmp stdio` using each row, then issue QMP `qmp_capabilities`, `query-status`, `query-cpus-fast` and `quit` in order.

| MACHINE | Additional arguments | Limit |
|---|---|---|
| `virt,gic-version=2,virtualization=off,secure=off` | `-cpu cortex-a72 -smp 4 -m 128M` | Probe configuration only |
| `raspi4b` | Model defaults | No firmware handoff observed |

No image was supplied and no guest ran in either probe. Four CPU objects establish neither secondary release nor hardware readiness. The [C review](2026-12-12-phase-c-closure.md) records measurable QEMU costs. [TCG instruction counting](https://www.qemu.org/docs/master/devel/tcg-icount.html) cannot predict on-board latency. Compare like workloads and retain board measurements separately.

### Why the first serial line matters

The [firmware configuration](https://www.raspberrypi.com/documentation/computers/config_txt.html) permits image selection and 64-bit mode. A linked ELF alone leaves image conversion, file selection and physical entry untested. The [boot chain](https://www.raspberrypi.com/documentation/computers/raspberry-pi.html), [firmware distribution terms](https://github.com/raspberrypi/firmware/blob/master/boot/LICENCE.broadcom) and [P7](../../../standards/architectural-principles.md#p7--no-proprietary-blobs) require a precise boundary. The old D7 text inferred a redistribution allowance from ADR-0004 that it does not grant. Keep proprietary components outside Tyrne deliverables. Check the exact prerequisites before committing to a supported path.

[UART routing](https://www.raspberrypi.com/documentation/computers/configuration.html#configuring-uarts) depends on pins, clock, controller and other users. A desktop OS configuration example cannot settle a bare-metal handoff. Require a capture tied to the new build before diagnosing later subsystems. The [flattened tree format](https://devicetree-specification.readthedocs.io/en/stable/flattened-format.html) supplies sizes, offsets and reservations. Check its extent against independently established accessible memory before deriving a usable map.

### Why service work can start early

The [Microkit manual](https://docs.sel4.systems/projects/microkit/manual/latest/) illustrates fixed protection domains and channels, including the possibility of receiving work before initialization completes. A small declared service graph can test readiness, failure and cost without a filesystem or dynamic loading. Tyrne still needs its own authority and lifecycle decisions. [ADR-0057](../../../decisions/0057-phase-c-isolated-owner.md) permits a single isolated owner per boot. Restart requires new evidence.

[RFC 9019](https://www.rfc-editor.org/rfc/rfc9019.html) identifies recovery after failed firmware updates as a design concern. Rehearse recovery with the actual device and release process before the sustained deployment. A successful emulator transport test does not supply physical connectivity.

## Adjustments

- [x] Before changing the order, record the overlap, joins and stop conditions in a planning ADR. Keep existing phase and milestone identifiers.
- [x] Before D1 implementation, refine the two D1 drafts, prepare the serial and first-boot tasks and give fixed services a separate entry decision.
- [x] At the roadmap revision, publish explicit handoffs, historical finding owners, rehearsal criteria and a route through unavailable hardware. Align live navigation and the first-run guide.
- [ ] At the first physical attempt, require build-matched evidence and document the last observed stage even on failure. Recheck each enabled service on the destination board.

### Follow-through after the review — 2026-12-13

The first three adjustments are complete. The physical observation belongs to [T-089](../../tasks/phase-d/T-089-verify-pi4-cold-boot.md) and the [service replay](../../../roadmap/phases/phase-e.md#integration-on-pi-4). Neither has run. The [current selection](../../../roadmap/current.md) remains D1.

| Independent pass | Reviewed source | Checked outcome |
|---|---|---|
| Sequencing 1 | `9d634e8` | `6de8fef` and `e7a777e` identify changed clauses, separate the lab rehearsal from installation and remove the firmware bundling assumption. |
| Sequencing 2 | `e7a777e` | `52a0bd6` assigns physical connectivity to E6 and defines the D1 compliance stop. After a complete reread, `99a5ae2` records [ADR-0058](../../../decisions/0058-hardware-and-service-milestones.md) as Accepted for planning. |
| Roadmap and README 1 | `18d173c` through `f0d0979` | `e8a0eaf` maps the BSP procedure and first interrupt checks to the right stage. Restores specific F, G and J acceptance conditions and separates field evidence from phase closure. |
| Roadmap and README 2 | Cumulative through `e8a0eaf` | `1063600` assigns the Pi diagnostic channel, separates approval evidence from milestone closure, preserves the G1 measurement scope and keeps H3 dependent on architecture-specific checks. |

Fresh readers covered each pass. These are documentation reviews. Implementation, platform and release approvals remain separate.

**Preservation checks.** Relative to `d464072` all 62 original milestones and tracks, 32 purpose anchors and five full July review inventories remain. E0 adds one milestone and one purpose. No existing task changed status. Four new drafts bring the total to 90 records, 84 Done and six Draft. [B0](../../../roadmap/phases/phase-b.md) explains the unused optional T-010 split.

**Decision index.** Regenerating rows from all 57 headers matched the [index](../../../decisions/README.md) exactly after adding 0058. Preserve 0034 as reserved and 0023 as Deferred with its original extended date. The 0041 → 0042 change is complete supersession. The limited scopes of 0010, 0011, 0022, 0028, 0030, 0037, 0050 and 0051 remain explicit. In particular 0022 retains the typed error and 0051 still governs ordinary pinned state despite its own two amendments. The following historical file slugs differ from literal normalized titles and remain unchanged for link stability. They cover 0001–0013, 0015, 0018, 0020–0022, 0024–0028, 0030–0032, 0035–0046 and 0048–0057.

**Reader checks.** In a clean export of `d464072` on macOS arm64, the debug console smoke, four-CPU ordinary smoke, release smoke without the greeting and interactive build and exit passed with QEMU 11.1.1. The seven README lines appeared in order after separating exception diagnostics. Host tests reported 461 passed and two ignored. Both documented Clippy aliases and formatting passed. All revisions in this review change Markdown only. These checks cover the published entry points. The earlier [Phase C evidence](../../reports/2026-12-12-pr51-merged-source.md) remains the source for multicore qualification.

## Next

- **Phase** — [D](../../../roadmap/phases/phase-d.md), planning.
- **Milestone** — D1.
- **First candidate** — T-086, Draft. No implementation is active.
- **Next review** — the sequencing review is complete. Review the boot decision before the scaffold and hold a D1 review at milestone completion.
