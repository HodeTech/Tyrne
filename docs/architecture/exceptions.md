# Exception infrastructure and interrupt delivery

The QEMU BSP installs EL1 vectors, handles current-EL timer IRQs and dispatches live EL0 SVCs through the kernel's typed syscall boundary. Other synchronous execution faults remain panic-class. This chapter separates installed infrastructure from runtime evidence and distinguishes cooperative context preservation, initial EL0 scrubbing and the incomplete asynchronous FP/SIMD trap-state contract.

> **Last verified against:** 2026-12-12; source 24b3a74b99276d485b191fcd90781b3663709d9c; owner [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md).

## Context

[T-012](../analysis/tasks/phase-b/T-012-exception-and-irq-infrastructure.md) implemented vectors/GIC/timer support; [ADR-0011](../decisions/0011-irq-controller-trait.md) (original value type, revised by [ADR-0052](../decisions/0052-pinned-preemption.md)) and [ADR-0010](../decisions/0010-timer-trait.md) define the traits. [T-021](../analysis/tasks/phase-b/T-021-syscall-dispatch.md), [ADR-0030](../decisions/0030-syscall-abi.md) and [ADR-0031](../decisions/0031-initial-syscall-set.md) added SVC dispatch. [T-028](../analysis/tasks/phase-b/T-028-el0-userspace-wireup.md) exercised real EL0 entry/exit, replacing the earlier EL1 proxy smoke. A [capability](../glossary.md) check belongs to syscall dispatch; trap entry supplies execution context, not authority by itself.

## Design

### Vector table at `VBAR_EL1`

[`vectors.s`](../../bsp-qemu-virt/src/vectors.s) contains 16 entries at 0x80-byte strides, with a 2-KiB-aligned base. Each four-entry group is sync, IRQ, FIQ, SError.

| Origin group | Base | Current behavior |
|--------------|------|------------------|
| Current EL, SP0 | `+0x000` | Panic-class entries. |
| Current EL, SPx | `+0x200` | Sync SVC decoder at +0x200; IRQ trampoline at +0x280; FIQ/SError panic. |
| Lower EL, AArch64 | `+0x400` | Live EL0 SVC path at +0x400; IRQ at +0x480 and other classes panic. |
| Lower EL, AArch32 | `+0x600` | Panic-class entries; no AArch32 user ABI. |

Primary migration installs the ordinary VBAR twice: its low alias before identity MMU enable, then its high alias during TTBR1 migration. During startup calls the primary temporarily installs stackless park vectors. It restores the high ordinary vector before IRQ admission. C1 peers retain the park vectors. An invalid vector/console mapping can still prevent useful fault diagnosis.

The shared sync trampoline compares ESR.EC to SVC64. Other sync faults call `panic_entry`; EL0 faults therefore panic the **whole kernel**, not merely the offending task. EL0 currently runs with DAIF masked (`0x3c0`), consistent with cooperative execution; lower-EL IRQ dispatch is not a working userspace-driver path.

The installed +0x200 path was the B5 EL1-stub proxy. The real +0x400 path was runtime-exercised by T-028 and is present in both [retained fresh debug/release traces](../analysis/reports/2026-10-13-t045-architecture-verification.md): two SVCs each, zero other exception events. These are manual raw-log counts; smoke.sh itself asserts profile markers and fault rejection, not exact SVC counts. Default hello does not exercise task_yield, IPC syscalls or IRQ delivery.

### Dispatch flow (IRQ path)

The current-EL IRQ trampoline saves a 192-byte frame containing x0–x18, LR, ELR_EL1, SPSR_EL1 and 16 reserved bytes. Callee-saved GPRs survive the ordinary Rust call ABI. Compile-time assertions pin each field offset and the 192-byte size, and require the Rust alignment to fit the 16-byte alignment supplied by assembly. Assembly leaves the reserved bytes unwritten. The Rust handler receives a raw pointer and leaves it unused. The future Phase C handler must initialize those bytes or represent them as uninitialized storage before borrowing a complete `TrapFrame`.

The IRQ path neither switches tasks nor mutates the scheduler.

```mermaid
flowchart TB
    V[Current-EL IRQ +0x280] --> F[Save frame and call irq_entry]
    F --> A{GIC acknowledge}
    A -->|None / spurious| R[Restore frame and ERET]
    A -->|timer 27| M[Mask timer source, EOI]
    M --> R
    A -->|other nonspurious IRQ| E[EOI then panic]
```

The IRQ frame saves GPRs and system state. Boot enables FP/SIMD, so [C3](../roadmap/phases/phase-c.md#milestone-c3--preemptive-scheduler-with-timer-tick) must preserve asynchronous state or enforce non-use before the tick and preemptive EL0. Phase D verifies the chosen behavior on real hardware.

### Syscall dispatch (sync / SVC path) — T-021

`SyscallTrapFrame` is 272 bytes and holds x0–x30, SP_EL0, ELR_EL1 and SPSR_EL1. The build verifies its size, alignment and every assembly-accessed field offset under [ADR-0046](../decisions/0046-compile-time-assembly-layout-checks.md). For an SVC64 dispatch, assembly reserves 528 more bytes for q0–q31, FPCR and FPSR and restores them on return. [ADR-0048](../decisions/0048-svc-fp-state-preservation.md) records the stack and control-flow contract. The input ABI uses x8 for number and x0–x5 for arguments. Status and payload return through x0–x7.

Actual EL0 SVC processing has a returning and a non-returning arm.

```mermaid
sequenceDiagram
    participant U as EL0 task
    participant V as Sync trampoline +0x400
    participant B as BSP syscall_entry
    participant K as Kernel dispatcher
    U->>V: SVC #0
    V->>B: saved GPR frame
    B->>B: resolve complete current table/window/AS binding
    B->>K: dispatch typed number and arguments
    alt Resume
        K-->>B: status and payload
        B->>V: write x0-x7
        V-->>U: restore and ERET
    else Reschedule
        K-->>B: self-yield effect
        B->>B: yield, resume later, set success status
        B->>V: return on same task's stack
        V-->>U: restore and ERET
    else Terminate
        K-->>B: self-exit effect
        B->>B: task_exit_current, abandon frame
        Note over B: Non-returning; no ERET to exiting task
    end
```

[ADR-0051](../decisions/0051-pinned-core-state.md) requires a matching live Task generation, registered AS, arena root and actual translation regime. A mismatch stops before dispatch or user return. The recorded table pointer is an opaque identity. The BSP verifies it against the owning slot and borrows that table for one call. A verified context missing its table or window receives empty authority and `NoCurrentTask` for control calls.

The decoder recognizes four default calls and number 5 with the `debug-console` feature. Disabled builds reject number 5 before capability lookup. When enabled, dispatch checks DebugConsole and CONSOLE_WRITE, then enforces the 4,096-byte limit. It validates the full range and normal USER pages before any output. Each 256-byte chunk rechecks its range and each page translation and permissions just before reading. DEVICE pages fault. The returned count covers bytes accepted for best-effort submission. IPC syscalls use bare primitives; blocking EL1 bridges are separate. [T-025](../analysis/tasks/phase-b/T-025-user-access-translation.md), [T-026](../analysis/tasks/phase-b/T-026-current-task-cap-table.md) and [ADR-0038](../decisions/0038-mmu-translate-and-user-access.md) supply the live user-memory/binding boundary.

`task_exit` dispatches away without reclamation. `task_yield` is wired but hello does not call it. Typed syscall-input errors must not be mistaken for general fault supervision. Specific exception panic diagnostics do not imply every kernel panic dumps registers.

### GIC v2 driver

[`QemuVirtGic`](../../bsp-qemu-virt/src/gic.rs) owns volatile distributor/CPU-interface MMIO. The primary disables SPIs and configures the distributor once. Each processor disables its own timer and PPIs, writes banked priorities and enables its interface. No SGI is sent during startup. `acknowledge` maps spurious IDs to None; recognized active IDs require EOI. Current timer arming enables PPI 27. Acknowledged unexpected IRQs receive EOI before panic; spurious None receives none.

The trait exposes enable/disable/acknowledge/EOI, not routing/priority configuration or userspace IRQ capability delivery. No device driver is woken by this handler. [UNSAFE-2026-0019](../audits/unsafe-log.md) covers the MMIO implementation and its retained verification boundaries.

### Generic-timer IRQ wiring

The virtual generic timer uses CNTVCT_EL0 and PPI 27. `arm_deadline(absolute_ns)` converts nanoseconds to ticks with **round-up** and saturating arithmetic, writes CNTV_CVAL_EL0, writes CNTV_CTL_EL0=`01` (enable/unmask), then enables the GIC line. `cancel_deadline` writes `10` (disable/mask), then disables the line. Pure conversion tests live in [`hal/src/timer.rs`](../../hal/src/timer.rs).

On IRQ 27, the handler writes CNTV_CTL_EL0=`10`, EOIs and returns. It does not schedule, rearm a periodic tick or wake a sleeping task. The audit/security records retain future arming/cancellation race and actual delivery-verification concerns. No default-demo caller arms a deadline, so fresh smoke does not close that gap. [UNSAFE-2026-0021](../audits/unsafe-log.md) records the timer-register writes.

### Idle's `wfi` activation

The installed idle entry loops WFI followed by `yield_now` with the activation callback; it does not explicitly unmask IRQs. First dispatch masks IRQs before abandoning its caller frame, and the cooperative context switch does not restore DAIF. Boot keeps DAIF masked through first dispatch; see [scheduler](scheduler.md#idle-task-and-structural-non-emptiness). Under [ADR-0026](../decisions/0026-idle-dispatch-fallback.md) it is a **fallback**, never the FIFO head. T-012 replaced the interim spin body with WFI; later fallback fixes prevent it displacing real ready work.

Default boot ends in Task A's completion busy-spin, so that path never selects idle or demonstrates WFI wake. Timer/GIC installation is infrastructure; an actual mask-state check and armed-deadline workload are needed before claiming delivery or idle wake. Existing historical B1 completion/Miri results are not newly pending solely because this chapter is refreshed; the explicitly retained IRQ-take audit gap is the remaining separate issue.

### IRQ-handler interaction with the raw-pointer scheduler bridge

The [ADR-0021 revision](../decisions/0021-raw-pointer-scheduler-ipc-bridge.md#revision-notes) extends the no-mutable-reference-across-switch rule to IRQ contexts. Current `irq_entry` has no mutable Scheduler borrow, so it does not add a scheduler alias or context switch. It runs with IRQ masking and handles only the recognized source. A future wake/preemption path needs deliberate ownership, atomic binding and trap-state work; it cannot inherit correctness merely by adding an on_timer call here.

## Implementation map

| Surface | Source / audit context |
|---------|------------------------|
| Vector entries and IRQ/sync frames | [vectors.s](../../bsp-qemu-virt/src/vectors.s), UNSAFE-2026-0020/0029. |
| IRQ and panic handlers | [exceptions.rs](../../bsp-qemu-virt/src/exceptions.rs), UNSAFE-2026-0020. |
| Typed syscall frame/current binding/effects | [syscall.rs](../../bsp-qemu-virt/src/syscall.rs), UNSAFE-2026-0029/0030 and bridge contracts. |
| GIC/timer implementation | [gic.rs](../../bsp-qemu-virt/src/gic.rs), [cpu.rs](../../bsp-qemu-virt/src/cpu.rs), UNSAFE-2026-0019/0021. |
| Vector/GIC/table publication and real EL0 registration | [main.rs](../../bsp-qemu-virt/src/main.rs), T-022/T-028 and UNSAFE-2026-0031/0032 amendments. |

These are existing audit scopes; this prose-only refresh introduces no new unsafe approval. Source and dated audit amendments take precedence over old adjacent comments.

## Invariants

- VBAR is aligned and installed before IRQ unmasking. It is rebased high before the boot transition disables TTBR0 walks and clears stale translations.
- Spurious acknowledgements do not EOI; recognized timer IRQ masks its source and EOIs; other active IDs EOI before panic.
- Syscall frame GPR layout matches assembly; each return/control effect follows its distinct resume/yield/terminate path.
- User-copy authority/range/page validation precedes debug output; default release decode rejects console 5 first.
- Current IRQ handling performs no scheduling. Asynchronous FP/SIMD preservation and IRQ-rich stack headroom are C3 gates. Per-task fault containment belongs to Phase E.

## Trade-offs

Panic-class unexpected exceptions simplify bring-up at kernel-wide availability cost. Ack, mask and EOI keep IRQ handling out of the scheduler. Returning SVCs preserve FP/SIMD state with a fixed stack and timing cost. The ordinary demo verifies synchronous entry, return and exit. The timer IRQ needs a workload that arms and delivers it.

## Open questions

Phase C owns atomic caller binding before C2/C3, then asynchronous FP/SIMD protection and IRQ stack high-water checks before C3 preemption. D8 verifies trap behavior on hardware. Phase E owns TaskFault supervision and lifecycle with untrusted services. A real deadline workload must satisfy the timer and idle-wake audit checks.

## References

- [Boot](boot.md), [memory management](memory-management.md), [HAL](hal.md), [scheduler](scheduler.md), [security model](security-model.md).
- [Kernel dispatcher and tests](../../kernel/src/syscall/dispatch.rs), [ABI](../../kernel/src/syscall/abi.rs), [unsafe audit](../audits/unsafe-log.md).
- [ADR-0037](../decisions/0037-el0-entry-context.md) (cooperative entry, see [ADR-0052](../decisions/0052-pinned-preemption.md) for preemption), [ADR-0039](../decisions/0039-userland-build-pipeline.md).
