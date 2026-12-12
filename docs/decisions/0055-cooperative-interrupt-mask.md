# 0055 — Mask interrupts through cooperative dispatch and idle

- **Status:** Accepted
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C technical decision delegated to Codex)

## Context

This ADR supersedes [ADR-0050](0050-qemu-secondary-start.md#entry-ownership-and-publication) only where step 6 calls for unmasking DAIF.I before ordinary dispatch, including the one-core case. PR #51 review found that instruction survived the replacement of the compatibility IRQ handler. The current [compatibility vectors](../../bsp-qemu-virt/src/vectors.s) treat an IRQ as terminal. [ADR-0052](0052-pinned-preemption.md) qualifies a separate return path only after all participants install their run state.

## Decision drivers

- Admission establishes membership. It gives no CPU a resumable asynchronous frame.
- Ordinary IPC makes progress by explicit handoffs. The idle fallback has no configured interrupt producer.
- The syscall ABI needs a real lower-EL caller. The EL1 test stub was retired with T-026.

## Considered options

1. Keep the primary masked across ordinary dispatch and cooperative idle.
2. Reintroduce the admission-time unmask.
3. Equip the entire cooperative path with preemptive vectors and a timer.

## Decision outcome

Choose option 1 for QEMU virt. Keep DAIF masked on the primary from entry through first dispatch, EL0 entry and the idle loop. Keep admitted cooperative peers masked in WFE. Keep the independent performance image masked too. Clear and verify SCTLR_EL1.UMA before user execution. Only lower-EL AArch64 EL0t `SVC #0` with all four masks set enters the cooperative syscall path. Current-EL synchronous exceptions take the terminal path. The retired EL1 stimulus in [ADR-0030](0030-syscall-abi.md) remains historical evidence.

Mask before scheduler state changes. A returning bridge restores its own saved state on the same CPU, including early rejection. A fresh or terminal handoff never restores an abandoned frame. Idle is still the [fallback](0026-idle-dispatch-fallback.md). It waits with WFI and retries scheduling if the wait returns. No interrupt delivery or bounded wake is promised. A workload requiring asynchronous wake must use the separate C3 execute protocol. None of the qualification, preemptive, IPC or memory images may unmask solely because admission completed.

### Simulation

| Step | Before | Action | After and observable effect |
|---|---|---|---|
| 0 | Primary masked | Validate all required records | Complete permits selection with I set. Failure prevents selection. |
| 1 | Selection pending | Mask, select and activate | EL1 inherits the mask. Cooperative EL0 enters with masked SPSR and UMA clear. |
| 2 | EL0 requests service | Enter through the lower vector | Resume restores the caller. An EL1 trap takes the fatal vector. |
| 3 | Running task yields | Save mask before mutation, activate and switch | Only the resumed invocation restores its mask. An early error restores immediately. |
| 4 | No ready task | Select idle and wait | No timer is armed. A returning wait retries the fallback selection. |

### Verification mapping

- 0 — [admission tests](../../test-hal/tests/qemu_start.rs) and [SMP observer](../../tools/check-smp.py).
- 1 — [Primary UMA clear and readback](../../bsp-qemu-virt/src/mmu_bootstrap.rs), [peer admission](../../bsp-qemu-virt/src/start_protocol.rs) and [EL0 entry](../../bsp-qemu-virt/src/cpu.rs). The [linked trampoline check](../../tools/check-svc-fp-state.py) verifies the saved DAIF test before dispatch. A disposable missing-I guest must take the terminal route. [Performance setup](../../bsp-qemu-virt/src/perf_bench.rs) shares first dispatch and the trampoline. The one-core comparison exercises that image. This is a source and linked-code argument plus guest observations at trap entry, without claiming continuous mask sampling.
- 2 — [EL0 controls](../../tools/test-el0-boundaries.py) and [audit](../audits/unsafe-log.md) UNSAFE-2026-0020, 0023 and 0032.
- 3–4 — [scheduler tests](../../kernel/src/sched/mod.rs) for mask restoration, the activation callback, switch observation and idle selection, plus UNSAFE-2026-0014. The tests establish fallback selection, without a wake guarantee.

### Dependency chain

1. [T-079](../analysis/tasks/phase-c/T-079-start-secondary-cores.md) owns admission. [T-080](../analysis/tasks/phase-c/T-080-establish-per-core-task-ownership.md) owns activation.
2. [T-081](../analysis/tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) and [T-082](../analysis/tasks/phase-c/T-082-enable-preemptive-scheduling.md) own the separate asynchronous contract.
3. [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md) checks the distinction on the PR revision.

## Consequences

### Positive

An ordinary handoff never intentionally exposes a fatal IRQ vector to an unmasked interrupt.

### Negative

A fully blocked cooperative image can wait indefinitely. The fixed demo requires no external wake. Introducing a blocking device requires a reviewed wake contract before enabling its interrupts.

### Neutral

PSCI, the syscall register ABI, secondary membership and the C3–C5 execute gates stay unchanged.

## Pros and cons of the options

1. Masking preserves the small cooperative switch and constrains the workload to synchronous progress.
2. Unmasking retains the old sequence but exposes a terminal vector before any complete return path exists.
3. Converging on the run vectors would support timer wake but would remove the independent cooperative control and require a different stack and frame contract.

## References

- [Exception architecture](../architecture/exceptions.md), [cooperative entry](0037-el0-entry-context.md) and [bounded IRQ return](0052-pinned-preemption.md).

## Acceptance, 2026-12-12

The proposal at `ceb3aa3` received independent kernel, contract and tooling review at `45315fd`. The reviewers required saved-mask evidence and precise idle limits. The updated decision and implementation at `ad578a6` passed cumulative review including both missing-I guests and the linked check. Accepted under delegated technical authority. This records the correction after review and does not imply earlier approval of the implementation or permission to close Phase C.
