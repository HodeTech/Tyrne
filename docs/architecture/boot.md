# Boot flow

The QEMU virt BSP enters at a low physical address, migrates to a shared high-half EL1 kernel and constructs the workload before dispatch. The ordinary image runs EL1 IPC and EL0 hello on CPU 0. The run images add a separate release and per-CPU task stacks as described below.

> **Last verified against:** 2026-12-12; source 35bd4e610b34194a928a155ecab2bee84c5cc20f; owner [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md).

## Context

[ADR-0012](../decisions/0012-boot-flow-qemu-virt.md) records the initial board layout; [ADR-0024](../decisions/0024-el-drop-policy.md) establishes EL1 entry. [ADR-0027](../decisions/0027-kernel-virtual-memory-layout.md) adds translation; [ADR-0033](../decisions/0033-kernel-high-half-migration.md) and its dated riders define high-half migration. The current image pipeline follows [ADR-0039](../decisions/0039-userland-build-pipeline.md). The BSP composes kernel mechanisms directly; there is no `BootInfo` value or portable `kernel_main(boot_info)` handoff.

## Design

### Stages of the cooperative boot

1. **Loader/reset.** QEMU loads the ELF at its physical load addresses and enters `_start_phys`. The literal first instruction masks DAIF. Nonzero affinity parks before stack or BSS access. EL2 drops to non-VHE EL1h; EL1 continues; unsupported ELs halt.
2. **Assembly initialization.** Set SP, enable FP/SIMD through CPACR_EL1, zero BSS, then branch to Rust `kernel_entry` with MMU off.
3. **Translation migration.** Emit the early low-address UART marker, install low vectors, enable identity translation, build/activate TTBR1 and rebase PC/SP/VBAR high. `kernel_main_high` disables/nulls TTBR0 and flushes low translations.
4. **Privileged setup.** Construct persistent high-address console/CPU, capture the boot timestamp, initialize PMM and wrap the bootstrap root as an AddressSpace. Initialize the management and empty fail-closed tables before loading the embedded hello image into its own AS. Configure GIC and report timer readiness; no deadline is armed by the default demo.
5. **EL0 task bring-up.** Resolve loaded AS capability, create Task capability, resolve the Task, create its separate table and seed DebugConsole/CONSOLE_WRITE only with the debug-console feature, then preflight the binding and publish the hello caller table before registration. Register EL1 B, EL1 A, EL0 hello and separate idle fallback; publish the scheduler, admit the configured CPU set, then keep DAIF masked through first dispatch.
6. **Dispatch.** Start with B. When hello is selected, activate its TTBR0, restore initial context and ERET to EL0. Hello attempts console output and exits through two SVCs in both profiles. The remaining EL1 exchange completes; Task A prints completion/elapsed and spins. Exit does not reclaim the old Task/AS/table/frames.

### Bootstrap ownership

The historical [StaticCell](../glossary.md) has been retired. [Primary and Owned](../../bsp-qemu-virt/src/primary.rs) check the full affinity, one-shot initialization and local borrow scopes. Only the raw switch and registered task-table handoffs use stable pointers. Each admitted CPU has a distinct scheduler and device bank. In the cooperative demo CPU 0 owns the tasks, caller tables and IPC state. Pinned execution confines each caller table to its owner and serializes shared endpoint operations. The PMM excludes bootstrap tables and all four stacks before it serves the loader. The measurement and MMU range workloads require one configured CPU. The perf image checks single-core membership before dispatch.

### Secondary startup

The [physical stub](../../bsp-qemu-virt/src/secondary.s) has a separate entry and never clears BSS. The original reset EL reaches the high primary continuation in x0. The banked GICv2 interface count must be one through four. Multiprocessor boot requires the EL1 HVC contract in [ADR-0050](../decisions/0050-qemu-secondary-start.md). The BSP checks PSCI version, both required features and the power state of every expected affinity before the first call.

The [coordinator](../../bsp-qemu-virt/src/startup.rs) issues one CPU_ON64 at a time. The low stub validates the token, EL and full affinity, enables translations using both populated roots and branches high. It retires TTBR0, acquires the configured count and claims one slot before installing SP. Each winner initializes only its own bank, records its registers, release-publishes Ready in assembly and parks with DAIF masked. Only CPU 0 logs the records after acquire. It checks that SP is within the correct stack, the recorded PC equals the linked `tyrne_record_pc` witness, translation controls match the permitted regime, and every powered-on affinity has the expected unique GIC target. The per-CPU scheduler bank addresses must be distinct. The requested mask describes configured slots, including failed slots, and appears as `present` in success records. The `online` mask represents the complete admitted set. One CPU bypasses the conduit.

A firmware error, duplicate claim during startup, invalid report or expired deadline prevents admission. [The protocol](../../bsp-qemu-virt/src/start_protocol.rs) has a one-second per-peer counter limit and a separate bound of one million consecutive unchanged samples. A firmware call that never returns requires the external watchdog. The primary selects SP_EL1 explicitly with DAIF masked. Rejection attempts a bounded diagnostic that distinguishes unsupported topology, primary GIC initialization failure and secondary startup failure. In run mode an abort wakes Ready peers without granting execution. A late report cannot change a terminal phase. A startup exception can take the stackless park path before UART output. The [QMP observer](../../tools/check-smp.py) independently bounds emulator execution and checks actual parked PCs and masks. This qualifies the QEMU TCG board only. No peer dispatches a task in C1.

### High-half migration (T-022 / ADR-0033)

The whole image is linked uniformly at `KBASE = 0xFFFF_FFFF_4008_0000`, loaded at `0x4008_0000`, with one `0xFFFF_FFFF_0000_0000` offset for image and direct map. Before migration, PC-relative references resolve to low runtime aliases. After migration, function/static references resolve high. The BSP compile-time assertion pins its offset to the HAL constant.

Low bootstrap tables use four frames; high L0/L1 use two more and share the low layout's L2 tables. The BSP enables TTBR1 walks, rebases SP and VBAR, then branches to the high function. Once PC/SP/vectors are high, it writes TTBR0=0, sets EPD0 and invalidates. A seventh reserved frame holds the immutable empty L0 used for EL1 tasks and idle. [ADR-0051](../decisions/0051-pinned-core-state.md) requires switching through that root and completing local invalidation before installing an incoming user root and clearing EPD0. TTBR1 stays privileged and shared. Hello gets separate USER pages.

The direct-map offset/migration mask are limited to physical addresses below 4 GiB. A future BSP with larger RAM/high peripherals must revisit them. Initial kernel RAM is RWX-equivalent; per-section permissions remain reserved as ADR-0034 in the [ADR index](../decisions/README.md).

### Boot-time sequence

This sequence expands the [overview](overview.md#boot-flow) with table publication and keeps EL1/EL0 interleaving explicit.

```mermaid
sequenceDiagram
    participant R as Reset assembly
    participant B as BSP Rust setup
    participant S as Cooperative scheduler
    participant U as EL0 hello
    R->>R: mask DAIF, drop EL2 if needed, set SP
    R->>R: enable FP/SIMD, zero BSS
    R->>B: kernel_entry
    B->>B: low UART, vectors, identity MMU
    B->>B: TTBR1 on; PC/SP/VBAR high; TTBR0 off
    B->>B: high console/CPU, timestamp, PMM, bootstrap AS
    B->>B: initialize management and FAILCLOSED_TABLE storage
    B->>B: load hello, initialize GIC and timer support
    B->>B: resolve AS, mint/resolve Task, prepare caller grants
    B->>B: preflight binding and publish USER_TASK_TABLE
    B->>S: register B/A/hello/idle, publish
    B->>B: admit configured cores and start masked
    S->>U: activate user TTBR0, restore context, ERET
    U->>B: console attempt SVC; exit SVC
    B->>S: terminate current without reclamation
    S->>S: finish EL1 reply; Task A prints and spins
```

[Historical debug/release evidence](../analysis/reports/2026-10-13-t045-architecture-verification.md) binds to source `4ad0b3d8a9d43310fcd937013131bffadcc803d7`. Both historical profiles show EL0 entry at `0x800000`, task exit and completion. Current development and release builds both support explicit console opt-in. Manual exception inspection finds two SVCs and no other exception events. Smoke gates markers/fault rejection, not the exact count. Release BadSyscallNumber is source-derived, not a printed return status. Neither run exercises timer delivery or idle/WFI.

### Memory map at boot

The linker defines physical load addresses and high VMAs separately; dynamic section sizes are intentionally not rendered as fixed addresses.

| Region | Physical / load address | Virtual address / reservation |
|--------|-------------------------|-------------------------------|
| Configured RAM | `[0x4000_0000, 0x4800_0000)` | Direct-map alias at offset + PA after migration. |
| Pre-image reserved RAM | `[0x4000_0000, 0x4008_0000)` | Excluded from PMM allocation. |
| Kernel `.text` start / reset | `0x4008_0000` | `KBASE = 0xFFFF_FFFF_4008_0000`; ELF entry remains low. |
| Vectors | Inside text, 2-KiB aligned | Low VBAR before migration, high VBAR after. |
| `.rodata`, `.data`, `.bss` | Following text at linker-derived LMAs | Corresponding VMA minus/plus the same offset. |
| Bootstrap tables | Seven 4-KiB frames inside `.bss` | `__boot_pt_start..__boot_pt_end`, 28 KiB; no separate output `.boot_pt` section. |
| Secondary stacks | Three 16 KiB slots from `__secondary_stacks` | Page aligned and reserved even for one CPU. |
| Primary stack | 64 KiB above secondary stacks | Page-aligned `__stack_top`, rebased before disabling TTBR0. |
| Task kernel stacks | Static 4-KiB buffers in the kernel image | Separate A/B/idle/hello stacks; hello's stack is SP_EL1. |
| Hello image / user stack | Fresh PMM frames, not fixed contiguous PAs | Current one-page image at VA `0x800000`, stack `0x801000..0x802000`, SP `0x802000`. |
| MMIO blocks | GIC `0x0800_0000..0x0900_0000`; UART block `0x0900_0000..0x0920_0000` | Same direct-map offset; hardware UART begins at `0x0900_0000`. |

The PMM excludes the low reservation, kernel image, BSS, bootstrap tables and stacks. The linked run image reserves four separate 16 KiB stacks with guard words. The [stack comparison](../../tools/reproduce-svc-stack-budget.py) bounds the exact compiled paths. No page-granularity guard or general stack bound for future handlers is implied.

### What `_start` does, line-by-line

[`boot.s`](../../bsp-qemu-virt/src/boot.s) is the actual assembly source:

| Order | Operation and purpose |
|-------|-----------------------|
| 1 | `msr daifset, #0xf`, before vector installation or Rust. |
| 2 | Check Aff3–Aff0 are zero. Read CurrentEL; EL2 writes HCR_EL2 with RW=1/E2H=TGE=0, SPSR_EL2=`0x3c5`, ELR_EL2=post_eret, then ERET. EL1 branches directly; unsupported ELs WFE-loop. |
| 3 | PC-relative address of `__stack_top` becomes SP before entering Rust. |
| 4 | Set CPACR_EL1.FPEN=3 and ISB, allowing compiler-generated FP/SIMD. |
| 5 | Zero `[__bss_start, __bss_end)` using 8-byte stores. |
| 6 | Branch to `kernel_entry`; defensive WFE loop if it returns. |

The EL drop preserves masked DAIF through SPSR. PC-relative link/load uniformity supplies correct pre-MMU addresses; it does not validate arbitrary firmware inputs. Unsupported EL halt has no pre-Rust console diagnosis. Initial EL0 register scrub happens later in the separate entry trampoline, not this BSS loop.

### Linker script responsibilities

[`linker.ld`](../../bsp-qemu-virt/linker.ld) uses `ENTRY(_start_phys)`, high section addresses and low `AT()` LMAs. `.text.boot` is retained first; `.text.vectors` is retained/aligned to 2048. BSS boundaries are 8-byte aligned, table frames 4096-byte aligned, and the bootstrap stack top 16-byte aligned. The seven table frames are BSS reservations; no memory-discovery or generic BootInfo map is produced. Unwinding/comment/note sections are discarded under the bare-metal abort profile.

### Panic path

After masked setup release, a run image takes [terminal failure](../architecture/exceptions.md#preemptive-exception-returns). On the ordinary path a non-primary panic parks with DAIF masked before UART access. The primary panic handler chooses the low/high UART alias based on the current stack regime, reconstructs the console, writes `!! tyrne panic !!` and formatted PanicInfo, then parks in the named masked rejection loop. There is no general register dump, backtrace, reset or task-supervisor recovery. The cooperative exception path reports the class, ESR_EL1 and class ID. An unhandled IRQ reports its class without acknowledging an interrupt or printing an IRQ number. ESR is diagnostic context only for asynchronous exceptions. The BSP handler emits these fields through formatted PanicInfo; the exception handlers do not pre-print or dump the saved frame. If bad translation also removes the vector/console mapping, diagnostic installation cannot guarantee recoverability.

## Invariants

- DAIF is masked at the first reset instruction; EL2-to-EL1 ERET carries that mask.
- SP/BSS/FP setup precede Rust; supported reset entries reach EL1 before privileged Rust setup.
- PC/SP/VBAR move high before TTBR0 is disabled; user activation installs the selected low AS before ERET.
- Published empty fail-closed and real caller tables precede `add_user_task`/`start`.
- User entry/stack and caller bindings come from the trusted loader/registration path; no arbitrary-image boot protocol is exposed.

## Trade-offs

Uniform high linking simplifies aliases and constrains the usable physical window. BSP-owned composition keeps boot concrete but is not yet portable machine discovery. Early UART aids diagnosis through a privileged, bounded best-effort sink. The PL011 permits 1,024 full-FIFO observations per submitted slice and drops the unsent suffix on saturation. Fixed task stacks and fail-stop one-shot setup simplify bring-up without providing guard pages, full rollback or resource recovery.

## Open questions

C2 retains each pinned bank and the C1 bootstrap stack for the entire boot. Concurrent user execution requires a separate run-mode release.

The [integration checks](../analysis/reports/2026-12-12-phase-c-verification.md) cover the pinned caller, asynchronous stack and actual WFI wake. [Phase D](../roadmap/phases/phase-d.md) must verify physical startup, translation and trap state. [Phase E](../roadmap/phases/phase-e.md) owns untrusted loading, service authority and lifecycle.

## References

- [BSP Rust setup and panic handler](../../bsp-qemu-virt/src/main.rs), [reset assembly](../../bsp-qemu-virt/src/boot.s), [linker](../../bsp-qemu-virt/linker.ld).
- [Memory](memory-management.md), [exceptions](exceptions.md), [HAL](hal.md), [scheduler](scheduler.md), [task loader](task-loader.md).
- [ADR-0035 PMM](../decisions/0035-physical-memory-manager.md), [ADR-0037 EL0 entry](../decisions/0037-el0-entry-context.md) (cooperative entry, see [ADR-0052](../decisions/0052-pinned-preemption.md) for preemption), [ADR-0038 user access](../decisions/0038-mmu-translate-and-user-access.md).
- [Unsafe audit](../audits/unsafe-log.md), [QEMU guide](../guides/run-under-qemu.md).

## Optional timer qualification

Setup, IPC contention and C5 waits stop at the first applicable limit of elapsed ticks, consecutive stalled samples or 20 million iterations. A peer may fail after Ready. An observer of an existing failure stops without reporting an initiating cause. Independent faults may have different initiators. Only competing setup expirations arbitrate for one report.

The [run gate](../../bsp-qemu-virt/src/run_gate.rs) starts only after complete ordinary admission. CPU 0 publishes the sealed input, completes a release store and wakes Ready peers. Peers install high fault vectors before Ready and CPU 0 before the setup release. Each CPU protects its controls and switches to its private stack under masks before publishing setup-ready. All setup reports must precede CPU 0's final acquire of the common failure word. Both bounded polls and a timer deadline protect the second gate. All participants recheck failure before first entry. The IRQ and preemption images share this gate. Before setup release, sticky failure wakes Ready peers and sends them to the masked stop path. On setup timeout, the first owner to claim failure reports the expiry. After 16 unsuccessful weak exchanges, the gate publishes failure and stops without assigning a timeout owner. Observers of an existing abort acknowledge stop without recording an initiating cause.

## Preemptive run handoff

The isolated `preempt` image prepares each immutable registration and distinct mutable table before CPU_ON. Its compatibility schedulers start empty and remain unused. The bootstrap controller still admits every bank. The run gate reserves a complete initialized slot and switches to each private SP_EL1 before setup-ready. After acquiring Execute each owner selects and activates its own root, installs the first frame, arms its timer and rechecks failure before ERET. An aborted decision cannot activate a task.

For `remote-ipc` the same pre-admission path prepares client and server grants and validates GIC target identities. In `memory-check` every owner first acquires Execute, then enters the [shared interval](memory-management.md#shared-translation-completion). All must detach and CPU 0 must complete retirement before releasing the IPC workload. Subsequent abort always defeats a successful verdict.
