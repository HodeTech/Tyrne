# Phase I — Mobile

**Stretch goal.** After F, G and H, demonstrate a physical phone-class prototype that displays a useful screen, responds to touch and reports battery state across sleep and wake. The first prototype excludes cellular, app distribution and a consumer release. The [port contract](phase-h.md#common-port-contract) supplies the starting point.

## Milestone I1 — ARM64 mobile SoC evaluation and target choice

Accept [the target decision](#adr-i1-mobile-target). Compare candidate devices using documented boot access, recovery, availability, power controls, display and touch information, firmware provenance and prior port experience. Select an exact model with a compliant path and spare recovery media. A development board can retire individual risks. Final credit requires the declared mobile device.

Require an observable cold boot, isolated service exchange and a working recovery method before panel integration. Stop if a required proprietary component would violate the project [principles](../../standards/architectural-principles.md#p7--no-proprietary-blobs).

## Milestone I2 — Display + touch stack

Accept [the display decision](#adr-i2-display-stack). Choose the smallest appropriate display path and explicitly assign panel, input and composition access. Reuse F2 bus contracts where applicable. Deliver display and touch drivers and a typed input service.

Show a readable local status view with visible touch feedback. Check edge targets, orientation, cancellation, repeated input, a missing input service and response time under load. Verify contrast, legible text, touch target size and a state indicator that does not rely on color alone. Record display memory and latency.

## Milestone I3 — Power management

Accept [the power decision](#adr-i3-power-management). Define allowed sleep states, wake sources, timer behavior, device quiescence, battery measurement and any frequency or scheduler changes. Revisit capability and buffer lifetimes over suspend.

Record idle and active consumption with a named method. Exercise repeated screen blank, sleep, timer and touch wake, low battery indication and unavailable battery data. Verify time continuity, service state, input responsiveness and bounded resource use after each cycle. After wake, mark expired readings as stale or unavailable until the source refreshes them. Test a delayed first reading and verify what the user sees. Document recovery from a failed resume.

## Milestone I4 — First prototype boot

Combine I1–I3 into one reproducible image. From power-off, show the status view, respond visibly to input, report battery state, sleep and return to service. Compare observed latency and energy with predeclared budgets. Repeat on the recorded configuration and retain a trace plus photographs or video with private information removed.

### Phase I closure

Review the operator journey, failures, accessibility observations, power evidence, restoration guide and remaining product gaps. Report exactly which device and features were demonstrated. [J](phase-j.md) is independently optional.

## ADR ledger for Phase I

> **Identity workflow (2026-10-13).** Under Accepted [ADR-0043](../../decisions/0043-documentation-corpus-consistency.md), each row below defines one stable milestone-plus-purpose planning identity. Assign the actual four-digit number only when filing via [write-adr](../../../.agents/skills/write-adr/SKILL.md); preserve the purpose identity as a historical alias in that record and link its ledger row to the filed ADR. Historical numeric aliases/notes below are evidence, not current allocations or reservations. The planning identity itself has no ADR status or implementation authorization.

| Planned identity | Purpose | Milestone | Historical aliases / notes |
|-----|---------|----------------|-------|
| <a id="adr-i1-mobile-target"></a>ADR-I1-mobile-target | Mobile target | I1 | Historical aliases (superseded 2026-10-13): ADR-0066; renumbered 2026-05-22, was ADR-0055 (cascade from the Phase C/D collision fix, MR-001) |
| <a id="adr-i2-display-stack"></a>ADR-I2-display-stack | Display stack architecture | I2 | Historical aliases (superseded 2026-10-13): ADR-0067; renumbered 2026-05-22, was ADR-0056 (cascade) |
| <a id="adr-i3-power-management"></a>ADR-I3-power-management | Power management scope | I3 | Historical aliases (superseded 2026-10-13): ADR-0068; renumbered 2026-05-22, was ADR-0057 (cascade; frees ADR-0057 for the Phase F5 field-update placeholder) |

## Open questions carried into Phase I

- **I1** decides whether a handset or equivalent phone-class development device can meet the demonstration. Recheck availability when work is selected.
- **I2 and I3** set measurable touch, readability, power and wake budgets against that device.
- **I4 review** decides whether further mobile work serves the home-device goal. Audio, cellular and broader packaging require separate scope decisions.
