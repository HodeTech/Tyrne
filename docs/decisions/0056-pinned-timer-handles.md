# 0056 — Bind QEMU deadline updates to the executing CPU

- **Status:** Accepted
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C technical decision delegated to Codex)

## Context

[ADR-0010](0010-timer-trait.md) describes a single current-core view and leaves the future interface for per-core timers open. [ADR-0052](0052-pinned-preemption.md) already assigns each admitted CPU its own comparator, timer controls and PPI. This is a contract recovery after PR 51 review exposed an ambiguity in the implemented handle ownership check. This decision supersedes only the deferred per-core interface choice in ADR-0010 for the pinned QEMU BSP.

## Decision drivers

Keep the existing object-safe interface, one deadline per local bank and the fail-stop rule for broken internal ownership. Prevent an incorrect handle from applying a requested arm or cancel.

## Considered options

1. Select the owner's initialized handle with the existing local CPU proof.
2. Add a caller-selected CPU number to each method.
3. Add a second trait with a remote timer protocol.

## Decision outcome

Choose option 1. Clock and resolution reads may use a shared immutable handle. Each handle published in a QEMU CPU bank designates that CPU. Validate reference identity against the executing CPU's immutable published handle before applying a deadline update. Exclude local IRQs while updating the comparator or control and local interrupt bank. Synchronize before changing PPI 27. The owner stays pinned throughout.

A mismatch is a kernel invariant failure. Never perform the requested update. Stop the caller. The separate terminal protocol may mask its local timer and notify peers of the failure. It grants no access to a foreign bank. A write made solely for shutdown is not a successful cancellation. No new user operation, migration or remote deadline service is introduced.

### Simulation

| Step | Condition | Effect |
|---|---|---|
| 1 | CPU 1 holds its initialized handle | Arm the local compare and enable the PPI under masks. |
| 2 | CPU 1 cancels its deadline | Disable local delivery and leave the comparator unchanged. |
| 3 | CPU 1 re-arms | Its timer delivers the qualification interrupt. |
| 4 | An update supplies a different handle | Stop before entering the update closure. During masked run setup the initiating owner alone records failure. Pre-run parking has no run cause. Terminal shutdown remains permitted. |

### Verification mapping

[Timer controls](../../tools/test-startup-timer.py) check the compare and banked PPI for steps 1–2 and actual interrupt delivery for step 3. For step 4 CPU 1 attempts both arm and cancel with the published primary handle in separate disposable guests. A zero update witness and exactly one CPU 1 failure distinguish rejection from shutdown. See [UNSAFE-2026-0021 and 0042](../audits/unsafe-log.md#pr-51-amendments-to-active-entries). Inspect [the owner check](../../bsp-qemu-virt/src/cpu.rs) and [terminal tail](../../bsp-qemu-virt/src/run_vectors.s) for the distinction between requested and shutdown writes.

### Dependency chain

[T-079](../analysis/tasks/phase-c/T-079-start-secondary-cores.md) establishes immutable membership. [T-081](../analysis/tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) qualifies the banks. [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md) checks the combined result.

## Consequences

### Positive

Existing timer clients keep their method signatures. No request can select another CPU by a numeric argument.

### Negative

Wrong-owner calls terminate the workload. A future migratable timer service needs a separately reviewed protocol.

### Neutral

The arithmetic, one-shot semantics, interrupt interval and clock source are unchanged.

## Pros and cons of the options

1. A pinned handle matches the existing fixed topology and needs an identity check on updates.
2. An explicit CPU number could describe placement, but would not grant authority over a bank or provide a delivery mechanism.
3. A remote interface could express migration. It would need new synchronization and completion semantics outside this workload.

## References

[Timer HAL](../../hal/src/timer.rs), [pinned storage](0051-pinned-core-state.md), [exception architecture](../architecture/exceptions.md).

## Acceptance, 2026-12-12

The proposal at `ff777c2` and clarified decision at `b95bf3f` received separate kernel and assurance review. Independent debug and release runs passed owner delivery and both wrong-handle controls with no entry to the requested update. Accepted under delegated technical authority. This records the correction after review and does not imply earlier approval of the implementation or permission to close Phase C.
