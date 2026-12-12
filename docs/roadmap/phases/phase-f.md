# Phase F — Smart-home deployment

**Exit bar.** One physical Tyrne device exchanges state and authorized commands with the maintainer's local hub and runs for seven uninterrupted days. Prove update and recovery first. Keep the first use case local, reversible and observable. Cloud services, voice control and a general consumer product remain outside this phase.

## Execution order

Enter after [Phase E](phase-e.md). Start with a disconnected bench. Prefer a sensor with a visible status indicator and a reversible command such as a sampling interval change. Decide the actual device, power source, expected event rate, failure behavior and hub during planning. Do the mechanical and software assembly for F4 in the lab. Under [ADR-0058](../../decisions/0058-hardware-and-service-milestones.md), **F5 precedes F4 field use**.

| Checkpoint | Required before proceeding |
|---|---|
| Disconnected prototype | F1 and F2 observations, defined safe state, bounded resource use and repeatable recovery by the operator |
| First hub trial | Offline F3 selection, E6 board link, preliminary G5 review, reviewed G2 primitives, protected channel including G3 when applicable and any relied-on G1 evidence |
| Installation | Successful F3 lab trial, F5 recovery on the target configuration, reviewed release and restoration instructions, explicit operator go-ahead |
| Closure | F4 field record and G5 feedback handoff. Final G5 review follows the observation period. |

## Milestone F1 — GPIO driver on Pi 4

Accept [the GPIO service interface](#adr-f1-gpio-service). Allocate pins explicitly and account for the serial console and other owners. Deliver a userspace driver and typed client. Verify an externally observable state change, refusal outside the granted range and the documented initial and failure states after restart.

## Milestone F2 — I2C and SPI drivers

Accept separate [I2C](#adr-f2-i2c-service) and [SPI](#adr-f2-spi-service) decisions. Specify address and chip-select authority, transaction limits and timeout recovery. Read a known I2C sensor and a known SPI device on real hardware. Compare each with a reference value or documented tolerance. Exercise a missing peripheral and demonstrate that a healthy client can still progress.

## Milestone F3 — Protocol choice (Matter / MQTT / both)

**Offline selection.** Accept [the smart-home protocol](#adr-f3-smart-home-protocol) against actual hub interoperability, available libraries, dependency review, memory and power budgets, commissioning and device removal. Pick the smallest supported protocol set. Record the required [G evidence](phase-g.md#deployment-prerequisites) before connecting.

**Isolated hub trial.** After the prerequisites pass, use a lab peer with the chosen protocol. Show a heartbeat and actual sensor state on a real hub. Observe a permitted command, an unavailable peer, reconnection, duplicate events and stale-state indication. Document identity and authorization checks, expected operator feedback and an independent [security review](../../analysis/reviews/security-reviews/README.md) of the protocol implementation. A successful TCP exchange alone leaves F3 open.

## Milestone F5 — Secure field update

Use a physical Pi 4 on the bench matching the intended deployment, including firmware, storage, layout, keys appropriate to the test environment and the actual boot chain. No installed F4 system is needed. Accept [the field update decision](#adr-f5-field-update) covering delivery, update authority, protected metadata, trust root, version policy, activation and recovery. Define and test capability checks for initiating an update, writing the inactive slot and requesting activation. Reconcile storage with E4 and E5. D5's RAM layout does not select the persistent slot format.

- Deliver a candidate to a running device without a physical reflash. Authenticate it with reviewed primitives before activation. Verify rejected candidates leave the active image unchanged.
- Stage in the inactive A/B slot. Confirm a valid new image only after defined health checks and a successful reboot. Demonstrate automatic return to the known-good slot after a failed boot.
- Rehearse interrupted delivery and activation, loss of power during a controlled lab test, and operator restoration. Record booted versions, retained state, attempt limits and time to recovery. Resolve the difference between authorized recovery and unacceptable version rollback.
- Preserve a repeatable record for the release configuration. Recheck any deployment differences before installation. Keep the trial on the bench if any required trust or recovery assumption is unresolved.

## Milestone F4 — First smart-home device

Install the qualified Pi 4 device after the preceding checkpoints. Record the configuration, placement, telemetry interval, expected readings, permitted commands, outage behavior, operating budgets and removal path in `docs/guides/first-smart-home-device.md`.

Run for **seven uninterrupted days** under representative load. Record boot continuity, memory use, drops, latency, disconnects and recovery. Require no crash, unplanned restart or unexplained memory growth. Confirm that real events reach the hub and approved commands produce the expected change. A gap in continuity evidence, changed candidate or restart requires a new measured window. Preserve failed attempts. Rehearse disruptive tests separately on the bench.

### Phase F closure

Review the physical installation, reproducible guide, field record and rollback evidence. Pass observed failures, operator experience and corrected assumptions to G5. Record the limits of the specific device and environment. A successful trial makes no general product claim.

## ADR ledger for Phase F

> **Identity workflow (2026-10-13).** Under Accepted [ADR-0043](../../decisions/0043-documentation-corpus-consistency.md), each row below defines one stable milestone-plus-purpose planning identity. Assign the actual four-digit number only when filing via [write-adr](../../../.agents/skills/write-adr/SKILL.md); preserve the purpose identity as a historical alias in that record and link its ledger row to the filed ADR. Historical numeric aliases/notes below are evidence, not current allocations or reservations. Acceptance criteria above require the future filed record to be Accepted; the planning identity itself has no ADR status or implementation authorization.

| Planned identity | Purpose | Milestone | Historical aliases / notes |
|-----|---------|----------------|------|
| <a id="adr-f1-gpio-service"></a>ADR-F1-gpio-service | GPIO service interface | F1 | Historical aliases (superseded 2026-10-13): ADR-0053; renumbered 2026-05-22, was ADR-0043 (cascade from the Phase C/D renumbering) |
| <a id="adr-f2-i2c-service"></a>ADR-F2-i2c-service | I2C service interface | F2 | Historical aliases (superseded 2026-10-13): ADR-0054; renumbered 2026-05-22, was ADR-0044 (cascade) |
| <a id="adr-f2-spi-service"></a>ADR-F2-spi-service | SPI service interface | F2 | Historical aliases (superseded 2026-10-13): ADR-0055; renumbered 2026-05-22, was ADR-0045 (cascade) |
| <a id="adr-f3-smart-home-protocol"></a>ADR-F3-smart-home-protocol | Smart-home protocol | F3 | Historical aliases (superseded 2026-10-13): ADR-0056; renumbered 2026-05-22, was ADR-0046 (cascade) |
| <a id="adr-f5-field-update"></a>ADR-F5-field-update | Field-update / OTA scheme | F5 | Historical aliases (superseded 2026-10-13): ADR-0057; new 2026-05-22 (master-review MR-021 — light placeholder; detailed design deferred to the ADR). ADR-0057 was previously also used by phase-i.md (I3, power management); phase-i was renumbered in this same pass (I3 → ADR-0068), so ADR-0057 is now uniquely this F5 placeholder — see the §Downstream-renumbering note in [phase-e.md](phase-e.md). |

The former tentative-number workflow is superseded by the dated identity workflow above; filed ADR numbers remain stable history per [ADR-0013](../../decisions/0013-roadmap-and-planning.md).

## Open questions carried into Phase F

- **F1–F2** choose the sensor, power budget and enclosure. Battery operation needs separate power evidence. Keep wired networking for the first installation.
- **F3 and preliminary G5** decide what must persist, whether storage protection is needed and how an operator removes the device.
- **F5** decides the transport, persistent A/B layout, update authority, key lifecycle and recovery policy. Reopen E storage or G primitives if their guarantees are insufficient.
