# Business review 2026-12-12 — Phase C integration

- **Trigger:** Maintainer-requested integration review under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md).
- **Scope:** [C1–C5](../../../roadmap/phases/phase-c.md), pre-PR.
- **Period:** [Preflight](2026-12-12-phase-c-preflight.md) through the [C5 review](2026-12-12-phase-c5.md) and T-085 on 2026-12-12.
- **Participants:** Codex assembled the business record in five sequential roles, drawing on the separate milestone reviews. The [corrective review](../../reports/2026-12-12-pr51-recheck.md#independent-review-record) records independent review sessions as orchestration attestations. Maintainer review remains open.

> **Pre-merge checkpoint.** The [closure review](2026-12-12-phase-c-closure.md) records the later completion decision and the D8 handoff.

## What landed

The nine [tasks](../../tasks/phase-c/README.md) now have a common test baseline. T-077 through T-079 admit and observe secondaries. T-080 pins execution state. T-081 and T-082 qualify asynchronous return and exercise rotation. T-083 and T-084 demonstrate directed delivery and safe retirement of the isolated translation inventory. The [commit map and controls](../../reports/2026-12-12-phase-c-verification.md#review-map) distinguish ordinary, qualification and combined workloads.

[T-085 integrated replay](../../reports/2026-12-12-phase-c-verification.md) on `35bd4e6`, one CPU, debug with console, using `-d int,unimp,guest_errors`. Two SVC exceptions, zero unexpected exceptions and one existing PL011 disabled-UART diagnostic. The UART is reproduced verbatim.

```text
tyrne: hello from kernel_main
tyrne: mmu activated
tyrne: high-half active
tyrne: pmm initialized (32571 frames available; 197 reserved)
tyrne: address-space-arena ready (1 / 8 slots used; bootstrap AS root = 0x400a2000)
tyrne: timer ready (62500000 Hz, resolution 16 ns)
tyrne: core 0 ready aff=0x0 target=0x0 pc=0xffffffff4008a420 sp=0xffffffff400bf040 stack=0xffffffff400b5000..0xffffffff400c5000 el=1 daif=0x3c0 tcr=0x2b5103590 ttbr0=0x0 ttbr1=0x400a6000 mair=0xff00 sctlr=0xc5183d bank=0xffffffff4009d710 present=0x1 online=0x1
tyrne: starting cooperative scheduler
tyrne: task B — waiting for IPC
tyrne: task A -- sending IPC
hello from userspace
tyrne: userspace task exited
tyrne: task B — received IPC (label=0xaaaa); replying
tyrne: task A — received reply (label=0xbbbb); done
tyrne: all tasks complete
tyrne: boot-to-end elapsed = 9992992 ns
```

### Delivery record

- `94ac20d` · 2026-12-12 · T-085 · Bind the first integration corrections to their rerun.
- `41d1697` · 2026-12-12 · T-085 · Order pending probes and pin the boot comparison.

- `4cb5913` · 2026-12-12 · T-085 · Bind integrated verification and the hardware handoff.
- `35bd4e6` · 2026-12-12 · T-085 · Keep registrations private and verify switch rejection.

- Commits for the five milestones are listed with their original [C1](2026-12-12-phase-c1.md), [C2](2026-12-12-phase-c2.md), [C3](2026-12-12-phase-c3.md), [C4](2026-12-12-phase-c4.md) and [C5](2026-12-12-phase-c5.md) reviews. Preparation and the B.2 prerequisite follow.
- [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) — Reviewed delivery of Phase C on development, Accepted. The five technical decisions are indexed in their milestone records.
- Tasks closed in Phase C — none. The [B.2 report](../../reports/2026-12-12-pr50-merged-source.md) records the separate prerequisite.

- `b3aec86` · 2026-12-12 · Preparation · fix(tooling): validate live milestone selection alongside tracks
- `2d55462` · 2026-12-12 · Preparation · docs(adr): propose ADR-0049 — reviewed Phase C delivery
- `251d21a` · 2026-12-12 · Preparation · docs(roadmap): clarify Phase C ownership and guest evidence
- `c99b8de` · 2026-12-12 · Preparation · fix(roadmap): reject ambiguous selections and align review gates
- `35ea6ae` · 2026-12-12 · Preparation · fix(tooling): reject multiple live milestone identities
- `fee0bde` · 2026-12-12 · Preparation · fix(tooling): require a delimited task milestone description
- `2c4e5ed` · 2026-12-12 · Preparation · docs(analysis): record both Phase C preparation reviews
- `9e6088d` · 2026-12-12 · T-075 · docs(roadmap): close B.2 after verified PR 50 integration
- `7732f9d` · 2026-12-12 · Preparation · docs(adr): accept ADR-0049 for Phase C delivery

## What changed in the plan

- Retained five milestones, five purpose identities and nine tasks. The [ledger](../../../roadmap/phases/phase-c.md#adr-ledger-for-phase-c) resolves them to ADR-0050 through ADR-0054. ADR-0049 permits reviewed local dependencies on development.
- Replaced the historical shared-scheduler assumptions with fixed ownership. The scoped revisions to activation and caller binding, IRQ tokens and exception entry keep the cooperative path available.
- Cross-core IPC uses a versioned publication and directed notification. Memory completion uses a fixed domain, software drain and broadcast maintenance without allocating ASIDs or introducing another work interrupt.

## What we learned

A successful hello trace says little about peer progress. Terminal state alone cannot establish that an intermediate race was exercised. Independent stopped-state observations now distinguish real overlap, a deliberate rejection and an inconclusive timeout. [Performance measurements](../performance-optimization-reviews/2026-12-12-phase-c-integration.md) also show that a one-core comparator pays for checks required by the new ownership model.

## Adjustments

- [x] Bind the final matrix, unsafe inventory and all nine architecture markers to a single source before handing off to the maintainer.
- [x] Keep both historical recommendations and the actual [readiness decisions](../../../roadmap/phases/phase-c.md#phase-c-readiness-index) visible. Preserve the separate [security limits](../security-reviews/2026-12-12-phase-c-integration.md).
- [ ] T-085 requires the final integration record after PR review. The [D8 handoff](../../reports/2026-12-12-phase-c-verification.md#hardware-handoff) applies at hardware review.

## Next

- Active phase: C
- Active milestone: C5
- Active task: None. All nine tasks are In Review.
- Next review trigger: maintainer PR review, then merged-source and first-main verification before explicit closure authorization.

## Second corrective review, 2026-12-12

The [review history and measurements](../../reports/2026-12-12-pr51-second-review.md) bind the latest local result to `ff81d4f5bcef4ec37104597507031d8abfa8c1ef`. The fixed workload now requires an empty delivery queue for normal completion. A failed start identifies the affected boot stage. The documented debug and release images can coexist, cancellation reaps active guests and diagnostics retain the selected executable and source identity. No graphical interface or new application ABI is part of this step. Scope remains the trusted QEMU workload. The maintainer retains integration and closure authority.
