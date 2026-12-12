# From first build to field evidence

Use this page when selecting work or interpreting a result. [Current focus](current.md) names the one selected milestone. The [phase index](phases/README.md) gives the order under [ADR-0058](../decisions/0058-hardware-and-service-milestones.md). Each phase owns its acceptance criteria.

## Choose the next experiment

| Situation | Useful next work | Evidence still owed |
|---|---|---|
| No Pi available | Decide the boot contract from documented facts. Build the parked ELF and bounded console when the decisions permit it. | Board-specific observations remain open. No purchase is needed to review a contract. |
| D1 lacks physical facts or a compliant platform path | Record the exact unknown, owner, unblock condition and a planning review before selecting E0 against closed C. | Resume board work only after resolving the platform question or obtaining the observation. Both D1 tasks keep their actual states. |
| D1 reviewed, D3 or D7 waiting | Select E0 on `virt`. Continue through the early E milestones as their own gates pass. | Prefer the short D7 run once ready. Return at a documented review boundary. |
| Board and adapter available | Run D7 on a known configuration. Preserve the last good image while adding interrupts, timer, boot data and mappings. | D8 still needs real multicore evidence. |
| D8 finishes first | Keep the board baseline and complete E0–E3 on `virt`. | Repeat the service scenario on the board before E4. |
| Software finishes first | Prepare the replay inputs and expected results. Focus on the remaining D checkpoints. | Neither a model nor an emulator transcript can clear the join. |
| Both paths pass separately | Run the [E integration check](phases/phase-e.md#integration-on-pi-4) on the combined source. | Any mismatch holds E4–E6. Reopen affected D8 observations on a shared-code change. |
| No supported board network | Finish local storage, loopback and isolated host tests as eligible. Record the missing physical transport. | Keep connected trials blocked. A host handshake cannot qualify a Pi interface. |
| No recovery or trust path | Continue disconnected lab demonstrations. Resolve missing G or F5 evidence on a non-deployed target. | No field run. Repeat qualification on any changed image or hardware. |

At a switch, preserve the last exact source, task status, outstanding observation, resume trigger and next review in the task and live pointer. Use `Blocked` for a started task that cannot proceed. Record a new selection before resuming work. Never infer task approval from a dependency diagram. Prepare the closure evidence before the last task is approved. Finalize the [business review](../analysis/reviews/business-reviews/master-plan.md) when all milestone tasks are Done and before selecting the next milestone. Retain the full reference QEMU regression trace and exception count separately from the target-specific evidence at every closure. Earlier phase-specific delivery exceptions expire with their scope.

## Read the first boot

| Stage | What a person can observe | What a pass establishes |
|---|---|---|
| Today | [QEMU demo](../guides/run-under-qemu.md) with IPC and a userspace exit | The selected virtual image reaches its completion marker. |
| D1 | Build report, linker map and parked path in the ELF | An inspectable layout. Expect no Tyrne text. |
| D3 | Output contract, host tests and optionally an emulator capture | A bounded transmit path. Physical routing remains unverified. |
| D7 | A fresh build identifier, a reset milestone and a final pre-park marker on a serial terminal | The selected image reached that point on one physical configuration. Silence afterward is expected. |
| D8 | Separate board runs for IPC, EL0, per-core activity, stops and memory completion | Only the recorded matrix and retained observations count. |
| Early E | A fixed service request, status snapshot and later a supervised recovery on `virt` | A small operator experience that must be repeated on Pi 4. |

No HDMI UI, login prompt, shell, network connection or general application loader is part of first boot. Firmware display activity cannot identify the Tyrne build. The serial format belongs to D3. A pre-park line alone cannot prove the CPU stayed parked.

### Prepare and run D7

1. **Freeze inputs.** Identify the board revision, RAM, firmware and configuration, serial controller and clock, pin assignment, electrical compatibility, adapter, terminal settings, power source and spare media. Verify the exact vendor documentation before connecting. Record firmware provenance separately. Keep proprietary material outside the project, builds and distributed artifacts under [P7](../standards/architectural-principles.md#p7--no-proprietary-blobs). Stop if the configuration cannot meet policy.
2. **Stage privately.** Build from the recorded source, inspect the ELF, compare the extracted image with load segments and hash the actual files on the intended media. Keep the previous known-good media separate. A packaging tool should produce a directory and manifest without writing a physical disk. The operator identifies spare media before any separate write.
3. **Capture from power-off.** Start a new timestamped capture before applying power. Name the expected build marker and an observation deadline in advance. Save startup noise separately from the Tyrne records. Check their order, identity and final marker. Record timeouts as failed observations.
4. **Discriminate.** Repeat from power-off with the same image, then a deliberately distinct known build marker. Confirm the checker rejects a stale or truncated capture. Restore the selected image and reproduce from the written guide. Account for every attempt, including inconclusive ones.
5. **Triage by last observation.** With no Tyrne line, recheck the capture setup, media selection and handoff separately. A wrong identifier invalidates the run. With a partial sequence, compare the last matched stage to the previous passing image and change one input at a time. Preserve the failed run before reverting. Stop on uncertain wiring, ownership or media identity.

## Decide where the device can run

| Last verified result | Next permitted experiment |
|---|---|
| [Combined E workload](phases/phase-e.md#phase-e-closure) | Build and exercise a disconnected sensor prototype. |
| F1, F2, offline F3 selection and [applicable G prerequisites](phases/phase-g.md#deployment-prerequisites) | Connect to the selected hub in an isolated lab. |
| Accepted target update design | Rehearse delivery on the bench. For network delivery require offline F3 selection and [G checks](phases/phase-g.md#deployment-prerequisites) for the update channel first. A hub-dependent path also needs a successful F3 hub trial. |
| G activation checks for the actual target | Rehearse F5 activation and recovery regardless of the delivery method. |
| Successful F3 and F5 on the target | Complete the [installation rehearsal](phases/phase-f.md#before-installation) and obtain the operator's decision. |
| Complete rehearsal, applicable G evidence and explicit approval | Perform [on-site setup](phases/phase-f.md#on-site-setup) with the operator. |
| Verified site setup and working alerts | Start the [supervised field window](phases/phase-f.md#seven-day-field-window) with a defined way to stop and restore. |
| Seven days within the agreed limits | Review this configuration for F closure and send the observations to G5. |

Keep the last working setup available. If a required result is missing, failed or inconclusive, stay in the lab. If a running pilot fails, restore the previous setup before requalification. A successful pilot provides evidence for one installation. A supported product would need a separate decision on supported configurations, maintenance, updates, end of support and release obligations.

## Record a result

Use a row per observation and link it from the task review. Give an independent reviewer enough information to repeat the run. Use the [retention decision](../decisions/0044-review-evidence-retention.md) for raw material. Keep private paths, identifiers and raw serial dumps out of the public summary. PR 51's local exception ended with that PR.

| Record | Minimum detail |
|---|---|
| Identity | Commit and dirty state, toolchain, command, target, profile, features, hashes of ELF, payload, configuration and relevant inputs |
| Environment | Host, model and version or board revision, firmware, participating CPUs, topology and capture equipment |
| Expected result | Specific observable, deadline, independent observation method and control that must fail |
| Actual result | Ordered markers, counts, timing source, unexpected events and each failed, skipped or repeated case |
| Interpretation | Pass, fail or inconclusive, scope limits, retained evidence reference and reproduction instructions |
| Disposition | Reviewer, owner, next action and reason to repeat, including any difference from the comparison source |

**Performance.** Set workload size, repetitions, warm-up, time source and acceptable change before measuring. Compare the same source pair, profiles, core counts and console mode on the same platform. Distinguish host wall time from guest counters. Report spread and worst observed latency alongside typical values, lost records, memory high-water mark and limits. Keep debug tracing separate. A faster run with missing work fails.

**Review.** Require the applicable host, target, QEMU, audit and independent reviews for each implementation. Confirm ordinary boot still works with experiments disabled. Retest affected scenarios after changes to source, tools, firmware, board, power management or device access. Keep release, task approval and milestone closure distinct. Follow the [release standard](../standards/release.md) for any published build.
