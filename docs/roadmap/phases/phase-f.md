# Phase F — Smart-home prototype and supervised home pilot

<a id="phase-f--smart-home-deployment"></a>

**At entry**, [Phase E closure](phase-e.md#phase-e-closure) provides a working service platform on a specific Pi 4. Start with a disconnected prototype. Keep it in the lab until the [installation decision](#before-installation).

**At exit**, one wired Pi 4 running Tyrne exchanges state and authorized commands with the maintainer's local hub and runs for seven uninterrupted days. Prove update and recovery first. Keep the first use case local, reversible and observable. Cloud services, voice control and a general consumer product remain outside this phase.

## Execution order

Choose the actual device, operator, power source, expected event rate, failure behavior and hub during planning. Recalculate the E resource budget with the sensor, protocol, protection and update workloads. Record how to detect a device that stops making progress and how to restore it independently of the failed service. Do the mechanical and software assembly for F4 in the lab. Under [ADR-0058](../../decisions/0058-hardware-and-service-milestones.md), **F5 precedes F4 field use**.

| Checkpoint | Required before proceeding |
|---|---|
| Completion of the disconnected prototype | F1 and F2 observations, defined safe state, bounded resource use and repeatable recovery by the operator |
| First hub trial | Disconnected prototype, offline F3 selection, E6 board link and [applicable G evidence](phase-g.md#deployment-prerequisites) including preliminary G5, reviewed G2 and the protected channel |
| Update delivery on the bench | Accepted F5 design. Network delivery requires offline F3 selection and [G connection checks](phase-g.md#deployment-prerequisites) for the update service. Complete the F3 hub trial first if delivery depends on that integration. |
| Update activation on the bench | [G activation checks](phase-g.md#deployment-prerequisites) on the target for every delivery method, including offline updates |
| Installation | Successful F3 lab trial, F5 recovery on the target configuration, [complete bench rehearsal](#before-installation), reviewed release and restoration instructions, explicit operator go-ahead |
| Start of measurement | [Successful setup on site](#on-site-setup) and a recorded start time |
| Closure | F4 field record and G5 feedback handoff. Final G5 review follows the observation period. |

## Milestone F1 — GPIO driver on Pi 4

Accept [the GPIO service interface](#adr-f1-gpio-service). Allocate pins explicitly and account for the serial console and other owners. Deliver a userspace driver and typed client. Verify an externally observable state change, refusal outside the granted range and the documented initial and failure states after restart.

## Milestone F2 — I2C and SPI drivers

Accept separate [I2C](#adr-f2-i2c-service) and [SPI](#adr-f2-spi-service) decisions. Specify address and chip-select authority, transaction limits and timeout recovery. Read a known I2C sensor and a known SPI device on real hardware. Compare each with a reference value or documented tolerance. Exercise a missing peripheral and demonstrate that a healthy client can still progress.

## Milestone F3 — Protocol choice (Matter / MQTT / both)

**Offline selection.** Accept [the smart-home protocol](#adr-f3-smart-home-protocol) against the selected hub’s documented support, available libraries, dependency review, memory and power budgets, commissioning and device removal. Pick the smallest supported protocol set. Map the exact network, addressing, discovery, enrollment, time and transport requirements to the E6 implementation and [G evidence](phase-g.md#deployment-prerequisites). Record which configuration and identity data persist, who may change them and how defaults are recovered. If a required facility is missing, return it to its owner before using the integration. The [readiness review](../../analysis/reviews/business-reviews/2026-12-13-device-readiness.md#a-week-of-uptime-can-hide-a-failed-device) explains why a transport check cannot select a protocol.

**Isolated hub trial.** After the prerequisites pass, use a lab peer with the chosen protocol. Show a heartbeat and actual sensor state on a real hub. Observe a permitted command, an unavailable peer, reconnection, duplicate events and stale-state indication. Document identity and authorization checks, expected operator feedback and an independent [security review](../../analysis/reviews/security-reviews/README.md) of the protocol implementation. A successful TCP exchange alone leaves F3 open.

## Milestone F5 — Secure field update

Use a physical Pi 4 on the bench matching the intended deployment, including firmware, storage, layout, keys appropriate to the test environment and the actual boot chain. No installed F4 system is needed. Accept [the field update decision](#adr-f5-field-update) covering delivery, update authority, protected metadata, trust root, version policy, activation and recovery. Define and test capability checks for initiating an update, writing the inactive slot and requesting activation. Reconcile storage with E4 and E5. Identify a writable path for update state and verify compatibility of retained configuration with both the new and restored images. D5's RAM layout does not select the persistent slot format.

- Deliver a candidate to a running device without a physical reflash. Authenticate it with reviewed primitives before activation. Verify rejected candidates leave the active image unchanged.
- Stage in the inactive A/B slot. Confirm a valid new image only after reboot and defined local health checks that include observable application progress. Verify that hub unavailability alone cannot trigger rollback.
- Test a failed boot and a valid candidate that boots but stops making progress before health confirmation. On the target, require automatic return to the known-good slot within predeclared time and attempt limits, without help from the stalled candidate or manual power cycling. Independently verify local application progress after recovery. The [F4 rehearsal](#before-installation) repeats the test on the assembled candidate and checks delivery of a fresh reading to the hub.
- Rehearse interrupted delivery and activation, loss of power during a controlled lab test, and operator restoration. Record booted versions, retained state, attempt limits and time to recovery. Resolve the difference between authorized recovery and unacceptable version rollback.
- Preserve a repeatable record for the release configuration. Recheck any deployment differences before installation. Keep the trial on the bench if any required trust or recovery assumption is unresolved.

## Milestone F4 — First smart-home device

### Before installation

Use a low-consequence, reversible sensor pilot. A room sensor with a visible status indicator and a changeable reporting interval is one example. Exclude safety functions and household automation that depends on the reading. Keep the existing household setup usable with Tyrne unplugged.

Record the proposed image and hardware, placement, power, operator, hub version, settings, expected readings, permitted commands, restore and removal instructions in `docs/guides/first-smart-home-device.md`. Set numeric limits **before testing** for time to useful data, freshness, accuracy, missing or duplicate updates, outage backlog, command response, recovery, CPU, memory and storage growth. Explain the limits using the sampling interval, operator need and measured platform margin.

Define the measurement plan before the rehearsal.

- Specify the observation and command schedule, the window boundaries and the time sources. Bound clock disagreement when measuring freshness or latency across systems.
- Match each scheduled reading to a distinct observation using a sample identifier or equivalent. Distinguish a known delivery loss from missing evidence about what happened.
- Set both immediate stop conditions and limits for the whole run. Name the operator, the independent monitor that alerts them when the device falls silent and the maximum response time. Verify the alert and restoration path.

Use independent observations at the device and hub. Preserve failed attempts. Rehearse disruptive cases on the bench, outside the field window.

| Operator question | Evidence needed before installation |
|---|---|
| Can I set it up from a clean device? | Follow the guide with test identities. Identify the intended device, enroll it, confirm the correct units and reading against a reference, and change one permitted setting. Show what survives a reboot. |
| Can I trust the displayed value? | Stop the source while the device stays online. The hub shows stale or unavailable within the declared limit. Restart the hub with old data present. Only a fresh reading restores current status. |
| What happens when the network fails? | Start offline, disconnect mid-stream and restart the peer. Observe bounded buffering or explicit loss, reconnect and distinguish late data from current readings. A repeated command must not repeat an unintended effect. |
| What happens when a component fails? | Interrupt a service and separately stop its progress without exiting. Detect both, show the degraded state and demonstrate the documented recovery or operator action within budget. Exercise unavailable or full persistent storage. |
| What happens after power loss or a bad update? | Cold-start after an interrupted state change. Confirm configuration and identity are consistent or explicitly require setup. Repeat F5 on the candidate and verify a fresh hub reading from the restored version. |
| Can I remove it? | Withdraw access, remove pairing and retained device data according to policy, verify the old association no longer works and demonstrate clean setup again. Restore the previous household setup without Tyrne. |

**Installation decision.** Require the E handoff, F1–F3 results, F5 rehearsal, the [applicable G checks](phase-g.md#deployment-prerequisites), reviewed restoration instructions and the complete bench record on the intended configuration. Qualify the assembled device through a normal reporting and maintenance cycle before leaving the bench. Resolve differences in the planned site configuration and specify the checks that require the site itself. Obtain explicit operator approval for this plan. Missing, failed or inconclusive prerequisites keep the device in the lab. This decision is separate from a public [release](../../standards/release.md#release-gates).

### On-site setup

After approval, verify the hardware, software, hub and local conditions against the approved plan before connecting. Apply the agreed enrollment procedure with the operator present. Confirm the intended device and peer, a fresh reference reading, the effect of a reversible command and a working alert path. Check the operator can restore the previous setup. Record the initial state and start time only after these checks pass. A mismatch, failed setup or missing observation stops the trial. Restore the previous setup and return to the bench. Setup time earns no field credit.

### Seven-day field window

Run for **seven uninterrupted days** under representative load. Observe boot continuity, actual sample times, hub receipt, command results, latency, disconnects, drops and resource trends. Require no crash, unplanned restart or unexplained memory growth. Confirm real events and the observed effect of authorized commands against the predeclared limits. An acknowledgement alone does not demonstrate a changed setting. Keep the independent monitor active throughout.

For example, a fixed one-minute interval gives 10,080 scheduled samples over seven days with the end instant excluded. Reconcile expected samples with unique observations, late and missing values. Count duplicates separately. If the reporting interval changes, calculate each interval separately. A week of heartbeats alone cannot pass.

**Stop and restore** if an immediate or cumulative limit is breached, a stale value appears current, monitoring fails, authority is uncertain or recovery is unavailable. Record the outcome, remove the pilot from use and follow the restoration guide. A gap in continuity evidence, changed candidate, restart or failed run requires a fresh measured window after correction and requalification. Do not average separate runs into one pass.

### Phase F closure

Review the installation, guide, field results, rollback and removal evidence. Hand the observations and remaining limitations to G5. At the end of the approved trial, remove the pilot and confirm restoration unless a further operating period has separate approval. Report the exact device, software, hub, operator and workload that passed. Another configuration must qualify its differences. Continued unattended operation, general distribution, safety-critical use and support for a fleet remain outside this verdict.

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
