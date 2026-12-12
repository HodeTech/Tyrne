# Exception infrastructure and interrupt delivery

The cooperative QEMU image handles EL0 SVCs under masks. The separate C3 qualification image installs complete IRQ vectors for timer delivery at EL1h and EL0t. Both paths stop on unsupported exceptions.

> **Last verified against:** 2026-12-12; source 35bd4e610b34194a928a155ecab2bee84c5cc20f; owner [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md).

## Context

[T-012](../analysis/tasks/phase-b/T-012-exception-and-irq-infrastructure.md) implemented vectors/GIC/timer support; [ADR-0011](../decisions/0011-irq-controller-trait.md) (original value type, revised by [ADR-0052](../decisions/0052-pinned-preemption.md)) and [ADR-0010](../decisions/0010-timer-trait.md) define the traits. [T-021](../analysis/tasks/phase-b/T-021-syscall-dispatch.md), [ADR-0030](../decisions/0030-syscall-abi.md) and [ADR-0031](../decisions/0031-initial-syscall-set.md) added SVC dispatch. [T-028](../analysis/tasks/phase-b/T-028-el0-userspace-wireup.md) exercised real EL0 entry/exit, replacing the earlier EL1 proxy smoke. A [capability](../glossary.md) check belongs to syscall dispatch; trap entry supplies execution context, not authority by itself.

## Design

### Vector table at `VBAR_EL1`

[`vectors.s`](../../bsp-qemu-virt/src/vectors.s) contains 16 entries at 0x80-byte strides, with a 2-KiB-aligned base. Each four-entry group is sync, IRQ, FIQ, SError.

| Origin group | Base | Current behavior |
|--------------|------|------------------|
| Current EL, SP0 | `+0x000` | Panic-class entries. |
| Current EL, SPx | `+0x200` | Fatal, including current-EL SVC. |
| Lower EL, AArch64 | `+0x400` | Live EL0 SVC path at +0x400; IRQ at +0x480 and other classes panic. |
| Lower EL, AArch32 | `+0x600` | Panic-class entries; no AArch32 user ABI. |

The primary installs the ordinary VBAR at its low and high aliases and temporarily uses stackless park vectors during startup. C1 compatibility peers retain park vectors. The run image installs the high fault vectors before a peer reports Ready and before the primary releases setup. Compatibility images never issue this release.

The cooperative sync trampoline accepts only a saved AArch64 EL0t state with all four DAIF masks, ESR.EC SVC64 and immediate zero under [ADR-0055](../decisions/0055-cooperative-interrupt-mask.md). Other sync faults call `panic_entry` and park the compatibility workload. Cooperative hello runs with DAIF masked (`0x3c0`). The dedicated preemptive run image instead admits EL0t with `0x340`, clearing I so local timer IRQs can drive preemption. [Run-mode exception returns](#preemptive-exception-returns)

The B5 EL1-stub proxy at +0x200 has been retired. The real +0x400 path was runtime-exercised by T-028 and is present in both [retained fresh debug/release traces](../analysis/reports/2026-10-13-t045-architecture-verification.md): two SVCs each, zero other exception events. These are manual raw-log counts; smoke.sh itself asserts profile markers and fault rejection, not exact SVC counts. Default hello does not exercise task_yield, IPC syscalls or IRQ delivery.

### Dispatch flow (IRQ path)

[ADR-0052](../decisions/0052-pinned-preemption.md) replaces the historical partial IRQ trampoline. After the masked C3 setup the `irq-check` image enables only EL1h and AArch64 EL0t IRQ delivery at +0x280 and +0x480. All other entries publish sticky failure without stack access. Each CPU installs a private 16 KiB SP_EL1 stack before publishing setup-ready. The first ERET transfers to a stackless loop. IRQs remain masked while any Rust handler runs.

```mermaid
flowchart TD
    I[EL1h or EL0t IRQ] --> F[Save complete frame and clear kernel FP controls]
    F --> A{Read IAR once}
    A -->|1020 to 1023| R[Restore and ERET]
    A -->|PPI 27| M[Silence local timer and complete EOI]
    A -->|Other active ID| E[Complete EOI and stop]
    M --> V[Verify frame, roots, masks, progress and guard]
    V -->|More samples| D[Rearm]
    D --> R
    V -->|Finished| T[Install masked terminal continuation]
    T --> R
```

The aligned frame stores X0–X30, SP_EL0, ELR, SPSR, all 32 128-bit Q registers, FPCR, FPSR, TPIDR_EL0, TPIDRRO_EL0, a privileged TPIDR_EL1 observation and a zero word. Rust pins every offset. Only the executing CPU can initialize its stack, and no user return can write the privileged bank ID. A 16-byte guard and exact entry address complement the compiled stack bound. The primary tests a sealed TTBR0 at both levels. Each CPU checks the high kernel root. Four timer samples per interval must show forward progress overall, accounting for TCG pauses between rearm and ERET.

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

[ADR-0051](../decisions/0051-pinned-core-state.md) requires a matching live Task generation, registered AS, arena root and actual translation regime. The compatibility entry checks that the GPR frame fits exactly at the top of the reserved cooperative EL0 kernel stack before reading it. A mismatch stops before dispatch or user return. The recorded table pointer is an opaque identity. The BSP verifies it against the owning slot and borrows that table for one call. A verified context missing its table or window receives empty authority and `NoCurrentTask` for control calls. Compatibility binding failures use `TYRNE_SVC_REJECTION`, with distinct root and table values. Dedicated run images use per-owner `TYRNE_CAUSE` for invariant failure, unexpected vector or panic. A peer that observes failure stops without publishing an initiating cause.

The decoder recognizes four default calls and number 5 with the `debug-console` feature. Disabled builds reject number 5 before capability lookup. When enabled, dispatch checks DebugConsole and CONSOLE_WRITE, then enforces the 4,096-byte limit. It validates the full range and normal USER pages before any output. Each 256-byte chunk rechecks its range and each page translation and permissions just before reading. DEVICE pages fault. The returned count covers bytes accepted for best-effort submission. IPC syscalls use bare primitives; blocking EL1 bridges are separate. [T-025](../analysis/tasks/phase-b/T-025-user-access-translation.md), [T-026](../analysis/tasks/phase-b/T-026-current-task-cap-table.md) and [ADR-0038](../decisions/0038-mmu-translate-and-user-access.md) supply the live user-memory/binding boundary.

`task_exit` dispatches away without reclamation. `task_yield` is wired but hello does not call it. Typed syscall-input errors must not be mistaken for general fault supervision. Specific exception panic diagnostics do not imply every kernel panic dumps registers.

### GIC v2 driver

[`QemuVirtGic`](../../bsp-qemu-virt/src/gic.rs) owns volatile distributor and CPU-interface MMIO. The primary disables SPIs and configures the distributor once. Each CPU disables its own timer and PPIs, writes banked priorities and enables its interface in combined EOI mode. The run fixture requires an empty initial acknowledgement. A real work or qualification signal at this point is completed and rejected before Execute. An admitted peer failure may already have requested stop. That token is completed before the observer stops.

The trait exposes enable/disable/acknowledge/EOI, not routing/priority configuration or userspace IRQ capability delivery. No device driver is woken by this handler. [UNSAFE-2026-0019](../audits/unsafe-log.md) covers the MMIO implementation and its retained verification boundaries.

### Generic-timer IRQ wiring

The virtual generic timer uses CNTVCT_EL0 and PPI 27. Reads are shareable. Under [ADR-0056](../decisions/0056-pinned-timer-handles.md), deadline writes require the published, pinned CPU handle and its local GIC bank. They run under IRQ exclusion and synchronize timer updates before PPI changes. `arm_deadline(absolute_ns)` converts nanoseconds to ticks with **round-up** and saturating arithmetic, writes CNTV_CVAL_EL0, writes CNTV_CTL_EL0=`01` (enable/unmask), then enables the GIC line. `cancel_deadline` writes `10` (disable/mask), then disables the line. Pure conversion tests live in [`hal/src/timer.rs`](../../hal/src/timer.rs).

The qualification image arms the banked virtual compare directly for a fresh 5 ms interval rounded up to a tick. On PPI 27 it verifies an enabled, unmasked, asserted source and masked handler state, disables and masks the timer, synchronizes and completes the original acknowledgement before rearming. The final sample leaves the timer quiescent. The ordinary demo arms no deadline.

### Idle's `wfi` activation

The cooperative idle entry loops WFI followed by `yield_now` with the activation callback; it does not explicitly unmask IRQs. First dispatch masks IRQs before abandoning its caller frame, and the raw assembly switch leaves DAIF alone. A returning bridge restores the saved mask on its own CPU. Idle has no guaranteed wake. Boot keeps DAIF masked through first dispatch; see [scheduler](scheduler.md#idle-task-and-structural-non-emptiness). Under [ADR-0026](../decisions/0026-idle-dispatch-fallback.md) it is a **fallback**, never the FIFO head. T-012 replaced the interim spin body with WFI; later fallback fixes prevent it displacing real ready work.

Task A ends the cooperative demo in a busy spin. The [pinned workload](scheduler.md#pinned-preemptive-mode) exercises a separate idle path with timer and directed wake checks.

### IRQ-handler interaction with the raw-pointer scheduler bridge

The [raw bridge](../decisions/0021-raw-pointer-scheduler-ipc-bridge.md#revision-notes) remains masked. IRQ qualification does not enter a cooperative context, inspect a borrowed scheduler or use that bridge.

## Implementation map

| Surface | Source / audit context |
|---------|------------------------|
| Cooperative vectors and sync frame | [vectors.s](../../bsp-qemu-virt/src/vectors.s), UNSAFE-2026-0020/0029. |
| Fatal compatibility paths | [exceptions.rs](../../bsp-qemu-virt/src/exceptions.rs), UNSAFE-2026-0020. |
| Run vectors, entry and local validation | [run_vectors.s](../../bsp-qemu-virt/src/run_vectors.s), [run.rs](../../bsp-qemu-virt/src/run.rs), UNSAFE-2026-0040 through 0042. |
| Typed syscall frame/current binding/effects | [syscall.rs](../../bsp-qemu-virt/src/syscall.rs), UNSAFE-2026-0029/0030 and bridge contracts. |
| GIC/timer implementation | [gic.rs](../../bsp-qemu-virt/src/gic.rs), [cpu.rs](../../bsp-qemu-virt/src/cpu.rs), UNSAFE-2026-0019/0021. |
| Vector/GIC/table publication and real EL0 registration | [main.rs](../../bsp-qemu-virt/src/main.rs), T-022/T-028 and UNSAFE-2026-0031/0032 amendments. |

These are existing audit scopes; this prose-only refresh introduces no new unsafe approval. Source and dated audit amendments take precedence over old adjacent comments.

## Invariants

- VBAR is aligned and installed before IRQ unmasking. It is rebased high before the boot transition disables TTBR0 walks and clears stale translations.
- Spurious acknowledgements require no EOI. All real acknowledgements complete once on their issuing interface after source handling.
- Syscall frame GPR layout matches assembly; each return/control effect follows its distinct resume/yield/terminate path.
- User-copy authority/range/page validation precedes debug output; default release decode rejects console 5 first.
- No nesting, scheduling, shared application writes or UART access in the qualification IRQ handler.

## Trade-offs

A complete frame costs 832 bytes and preserves FP/SIMD even across compiler-generated vector instructions. Separate vectors keep the cooperative SVC spill and IRQ stack budgets independent. An unsupported exception invalidates the whole workload.

## Open questions

C4 verifies independent wake and stop delivery with the receiver timer disabled. Phase D checks the hardware contract. Phase E owns fault supervision and lifecycle for untrusted services.

## References

- [Boot](boot.md), [memory management](memory-management.md), [HAL](hal.md), [scheduler](scheduler.md), [security model](security-model.md).
- [Kernel dispatcher and tests](../../kernel/src/syscall/dispatch.rs), [ABI](../../kernel/src/syscall/abi.rs), [unsafe audit](../audits/unsafe-log.md).
- [ADR-0037](../decisions/0037-el0-entry-context.md) (cooperative entry, see [ADR-0052](../decisions/0052-pinned-preemption.md) for preemption), [ADR-0039](../decisions/0039-userland-build-pipeline.md).

## Preemptive exception returns

In the [preemptive image](scheduler.md#pinned-preemptive-mode) the lower AArch64 synchronous vector also saves the complete 832-byte context. Only SVC64 from the registered EL0t context may dispatch. Other exceptions publish stop. The ABI status and payload occupy X0–X7. A successful yield stores its completed result before suspending. Exit selects another user or a clean masked idle continuation. The privileged thread pointer remains local.

The stack budget includes the full reservation above masked setup, SVC, IRQ and idle polling. None overlap. The EL1 idle IRQ can interrupt only the stackless delivery boundary. Masked service never suspends a kernel stack. Guard checks supplement the linked call chain. The [observer](../../tools/test-preempt.py) examines the linked vector entries, timer traces and per-CPU stopped words without UART coordination.

An IRQ without a controller acknowledgement checks the interrupted regime and stop state before returning. It changes no timer, rotation counter or active task. A verified execution missing its table or window uses empty authority. A conflicting borrow or unverifiable execution triggers terminal stop. Every valid exit word retires its task. The fixture records expected values only for external qualification.

The [C4 transport](hal.md#directed-qemu-notifications) services each SGI between the complete save and restore. An SGI leaves the local compare intact and never rotates a task by itself. Only a timer tick or a masked selection point changes eligibility. The terminal tail signals all other admitted interfaces directly through the permanent high Device alias. A peer that observes the request stops without rebroadcast. Diagnostics and acknowledgement remain separate.

The [C5 interval](memory-management.md#shared-translation-completion) runs after stack admission with all masks set, before timer arming. The high vector remains live even while TTBR0 changes. Fault, panic and invariant paths store Aborted on the same word used for the controller's conditional release. They then publish failure and notify the admitted peers. Every observer of Aborted stops without competing to publish a cause. The isolated probes issue no syscall. Application entry still checks the terminal state after release and before return.
