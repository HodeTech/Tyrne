# Business review 2026-12-12 — Phase C closure

- **Trigger:** Phase closure after maintainer integration and explicit authorization.
- **Scope:** C1–C5 and T-085, fixed QEMU workloads on one to four CPUs.
- **Period:** [Local integration verdict](2026-12-12-phase-c-integration.md) at `b853420` through PR 51 closure on 2026-12-12.
- **Participants:** Codex performed the five business review roles. A separate reviewer verified all [100 task items](../../reports/2026-12-12-pr51-approval.md). The maintainer merged the PR and authorized completion.

## What landed

**Verdict.** Close Phase C and mark T-077–T-085 Done. The [signed squash and first main run](../../reports/2026-12-12-pr51-merged-source.md) meet the integration requirements.
The [commit map](../../reports/2026-12-12-phase-c-verification.md#review-map) and milestone reviews for [C1](2026-12-12-phase-c1.md), [C2](2026-12-12-phase-c2.md), [C3](2026-12-12-phase-c3.md), [C4](2026-12-12-phase-c4.md) and [C5](2026-12-12-phase-c5.md) preserve the earlier work.

### Completed tasks

- [T-077](../../tasks/phase-c/T-077-decide-secondary-start-contract.md) · Bound the startup decision to the verified B.2 merge.
- [T-078](../../tasks/phase-c/T-078-establish-bootstrap-ownership.md) · Established bootstrap ownership and serialized physical allocation before peer admission.
- [T-079](../../tasks/phase-c/T-079-start-secondary-cores.md) · Started secondary CPUs and checked unique membership, failure reporting and parking.
- [T-080](../../tasks/phase-c/T-080-establish-per-core-task-ownership.md) · Bound tasks and execution state to their owning cores.
- [T-081](../../tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) · Verified returning interrupt state and core-local timer handling.
- [T-082](../../tasks/phase-c/T-082-enable-preemptive-scheduling.md) · Demonstrated timer-driven rotation of non-yielding tasks and idle wake.
- [T-083](../../tasks/phase-c/T-083-implement-cross-core-ipc.md) · Verified capability-gated cross-core IPC, directed notification and drained retirement.
- [T-084](../../tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) · Verified cross-core translation completion before isolated backing reuse.
- [T-085](../../tasks/phase-c/T-085-verify-phase-c-integration.md) · Reconciled the combined matrix, reviews, recovery procedure and hardware handoff.

### Integrated smoke

The closure replay used the `c9f97e2` debug console ELF, one Cortex-A72 and QEMU 11.1.1 TCG.
With `-d int,unimp,guest_errors`, the log recorded two SVC exceptions from EL0, zero unexpected exceptions and one disabled-UART diagnostic.
The complete UART output follows. Dedicated preemptive and multicore evidence is [recorded separately](../../reports/2026-12-12-pr51-merged-source.md#exact-merge-rechecks).

```text
tyrne: hello from kernel_main
tyrne: mmu activated
tyrne: high-half active
tyrne: pmm initialized (32570 frames available; 198 reserved)
tyrne: address-space-arena ready (1 / 8 slots used; bootstrap AS root = 0x400a3000)
tyrne: timer ready (62500000 Hz, resolution 16 ns)
tyrne: core 0 ready aff=0x0 target=0x0 pc=0xffffffff40081980 sp=0xffffffff400c0040 stack=0xffffffff400b6000..0xffffffff400c6000 el=1 daif=0x3c0 tcr=0x2b5103590 ttbr0=0x0 ttbr1=0x400a7000 mair=0xff00 sctlr=0xc5183d bank=0xffffffff4009dd20 present=0x1 online=0x1
tyrne: starting cooperative scheduler
tyrne: task B — waiting for IPC
tyrne: task A -- sending IPC
hello from userspace
tyrne: userspace task exited
tyrne: task B — received IPC (label=0xaaaa); replying
tyrne: task A — received reply (label=0xbbbb); done
tyrne: all tasks complete
tyrne: boot-to-end elapsed = 8338000 ns
```

### Decisions since the previous review

- [ADR-0055](../../../decisions/0055-cooperative-interrupt-mask.md) · Mask interrupts through cooperative dispatch and idle · Accepted.
- [ADR-0056](../../../decisions/0056-pinned-timer-handles.md) · Bind QEMU deadline updates to the executing CPU · Accepted.
- [ADR-0057](../../../decisions/0057-phase-c-isolated-owner.md) · Claim one isolated memory owner per boot · Accepted.

### Commits since the previous review

The following first-parent development commits and main squash all date to 2026-12-12.
The earlier B.2 parent `ad62fca` is covered by the [PR 50 verification](../../reports/2026-12-12-pr50-merged-source.md).

- `ceb3aa3` · T-085 · docs(adr): propose ADR-0055 for masked cooperative dispatch
- `3b7d672` · T-077, T-079, T-080, T-081, T-082, T-083, T-084, T-085 · fix(phase-c): enforce admission, handoff and guest evidence contracts
- `45315fd` · T-077, T-085 · audit(phase-c): map every review scope to the control checklist
- `ad578a6` · T-079, T-081, T-082, T-085 · fix(phase-c): preserve fault attribution and verify masked entry
- `ff777c2` · T-081, T-085 · docs(adr): propose the pinned Timer update contract
- `b95bf3f` · T-081, T-085 · fix(tooling): require live guests and check timer rejection
- `3ba273d` · T-077, T-079, T-081, T-085 · docs(adr): accept scoped mask and pinned timer corrections
- `43a62aa` · T-085 · ci: validate workflow files with a digest-pinned actionlint
- `f8ae9c7` · T-050, T-067, T-077–T-085 · docs(review): reconcile Phase C evidence and record PR 51 rechecks
- `fbd2ff2` · T-075, T-085 · chore(roadmap): reconcile the merged PR 50 parent on development
- `1957a68` · T-084, T-085 · docs(adr): propose ADR-0057 for isolated boot ownership
- `9eab2c1` · T-084 · docs(adr): clarify retirement checks and verification
- `097a15a` · T-084 · docs(adr): accept ADR-0057 after ownership review
- `8e75cdc` · T-077–T-085 · fix(kernel): bound boot ownership and verify run completion
- `efefcbe` · T-077, T-078, T-079, T-080, T-082, T-084, T-085 · fix(kernel): require fresh roots and cover every cooperative EL0 path
- `3be30af` · T-077, T-084, T-085 · docs(phase-c): reconcile runtime contracts and historical review scope
- `ff81d4f` · T-079, T-080, T-081, T-082, T-083, T-084, T-085 · fix(qemu): close observer startup races and check IPC unlock ordering
- `a1e1418` · T-077–T-085 · docs(phase-c): bind the second PR review to verified source and evidence
- `791fc79` · T-083, T-085 · test(ipc): tolerate bounded reservation loss in wake fixtures
- `b1fbafd` · T-083, T-085 · docs(phase-c): record ARM64 wake fixture verification and replay
- `c9f97e2` · T-077–T-085 · feat(kernel): enable Phase C multicore execution on QEMU virt (#51)

The post-merge bookkeeping on development comprises the following commits before this closure record.

- `cc2b123` · T-085 · chore(roadmap): reconcile the PR 51 squash on development
- `d176a8f` · T-086 · docs(roadmap): open T-086 — decide the Pi 4 boot flow
- `45e38e1` · T-085 · docs(arch): verify the nine chapters against the PR 51 merge
- `db56a69` · T-087 · docs(roadmap): open T-087 — scaffold the Pi 4 BSP

## What changed in the plan

- All five milestones keep their original order. The B.2 T-067 rejection gate has real EL0 evidence for the exercised scope. Recheck it on any expansion of authority.
- ADR-0055 supersedes the cooperative mask clause of ADR-0050. ADR-0056 and ADR-0057 narrow timer and memory ownership. The [delivery rider](../../../decisions/0049-phase-c-reviewed-delivery.md#delivery-record-for-pr-51-2026-12-12) preserves the acceptance-order exception.
- The original D2 acknowledgement item has QEMU evidence. [D8](../../../roadmap/phases/phase-d.md#milestone-d8--qemu-parity-on-pi-4) now requires C1–C5 in full. The two new D1 draft tasks separate the decision from the board build. No hardware work has started.

## What we learned

An available lock can still reject an attempt before any callback runs. The [wake fixture](../../reports/2026-12-12-pr51-second-review.md#arm64-miri-fixture-follow-up) retries that case within a bound and still tests exclusion with a single probe.
Event ordering also mattered for the guest observers. A readiness marker alone cannot establish that a remote operation completed.

The [paired measurements](../../reports/2026-12-12-pr51-second-review.md#fresh-one-cpu-measurements) show an observable cost on the one-CPU control. Median debug time from high-half entry to completion grew from 4.590 to 6.841 ms across 60 pairs against B.2. The two C2 comparisons measured switch increases of 6.99% and 8.51% and IPC increases of 11.89% and 17.21%. The evidence does not isolate a single cause. Retain the ownership and mask checks.

## Adjustments

- [x] Bind closure to a verified tree, a fresh ordinary trace, the [approval audit](../../reports/2026-12-12-pr51-approval.md), the [architecture inventory](../../reports/2026-12-12-pr51-merged-source.md#architecture-and-review-inventory) and the first main run.
- [ ] At the next squash, verify the parsed final audit and review trailers before integration. Keep the [recorded PR 51 exception](../../reports/2026-12-12-pr51-merged-source.md#approval-dispositions) visible.
- [ ] At the next measurement handoff repeat the same one-CPU comparison. Before any dynamic admission or recovery, revisit [K5](../../reports/2026-12-12-phase-c-checklist.md#second-corrective-candidate) and the resource lifetime assumptions.
- [ ] At D8, execute the [hardware matrix](../../reports/2026-12-12-pr51-merged-source.md#hardware-handoff) against the actual board and account for every change since the integrated baseline.

## Next

- Active phase: [D](../../../roadmap/phases/phase-d.md), planning.
- Active milestone: D1.
- Active task: None. [T-086](../../tasks/phase-d/T-086-decide-pi4-boot-flow.md) is the next draft, followed by [T-087](../../tasks/phase-d/T-087-scaffold-pi4-bsp.md).
- Next review trigger: review the D1 boot proposal before acceptance, then review D1 at the first build and configuration milestone.
