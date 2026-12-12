# 0050 — Secondary startup and bootstrap ownership on QEMU virt

- **Status:** Proposed
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C technical decision delegated to Codex)

## Context

This files [ADR-C1-secondary-core-start](../roadmap/phases/phase-c.md#adr-c1-secondary-core-start).
The [merged B.2 kernel](../analysis/reports/2026-12-12-pr50-merged-source.md) loads an ELF at physical `0x40080000` with code linked at `0xffffffff40080000`.
Replaying [primary entry](../../bsp-qemu-virt/src/boot.s) would clear live BSS and reuse a stack.
The [current CPU interface](0008-cpu-trait.md) supplies local operations. A general safe method accepting an arbitrary physical entry would grant authority to execute unverified code.

An independent reset observation of `ad62fca` used QEMU 11.1.1 TCG with 1, 2 and 4 Cortex-A72 CPUs and the separate debug ELF identified in the merged-source archive.
QMP showed EL1h, zero x0, dense affinities starting at zero, a GICv2 CPU count matching the requested count and powered-off secondaries.
The saved PC alone looked identical on all cores.
No FDT header or DTB ROM was present in the 512 KiB RAM prefix. QEMU can omit a generated DTB when it exceeds the ELF gap.
The EL2 control selected SMC. Secure boot disabled the PSCI conduit and reached the unsupported-EL park.
These observations establish the starting conditions only.

## Decision drivers

- Bound storage and failure time without depending on an interrupt or a heap.
- Keep authority, stack choice, Rust lifetime and publication independent of UART timing.
- Retain the single-core ABI, early failure path and one-shot measurement workload.

## Considered options

1. Use QEMU's GICv2 configuration plus PSCI checks and a BSP-private physical entry.
2. Change the boot protocol to provide a validated device tree and enumerate its CPU nodes.
3. Start all CPUs simultaneously and elect the initializer in reset assembly.

## Decision outcome

Choose option 1 for `-accel tcg -M virt,gic-version=2,virtualization=off,secure=off -cpu cortex-a72 -m 128M -smp N -kernel ELF`.
The supported topology is a single cluster of one through four CPUs. Qualify 1, 2 and 4 explicitly.
One core retains the ordinary local path and needs no PSCI call.
Keep existing single-core EL2 normalization under [ADR-0024](0024-el-drop-policy.md). Reject an EL2 multiprocessor launch before issuing HVC.
Unsupported reset ELs park with DAIF masked.
Do not discover the conduit by trapping. Use the board contract and preserve the primary's original EL through normalization.
Keep `perf-bench` and the isolated MMU range fixture single-core, rejecting an incompatible count before entering their special paths.

### Topology and authority

Only affinity zero can initialize BSS, translation tables and globals. Guard that path before changing SP or memory.
Read `GICD_TYPER[7:5] + 1` as the configured count specifically because QEMU sets GICv2's CPU count from the machine.
Reject a count outside the supported bound before indexing or issuing a request.
Extract MPIDR Aff3 at bits 39–32 and Aff2–Aff0 at bits 23–0, ignoring non-affinity fields.
Require zero Aff3–Aff1 and an in-range Aff0 before constructing a dense index.
On SMP read each banked GIC target byte separately. Require distinct one-hot targets and validate their union against the QEMU interface mask. A uniprocessor target read can be zero and supplies no remote destination.

Use HVC immediate zero and the SMCCC convention. Check PSCI version 1.x and `PSCI_FEATURES` for both 64-bit operations.
Use level-zero `AFFINITY_INFO` to require the primary ON and each expected peer OFF before any launch. This establishes presence.
Keep the HVC wrapper private to the coordinator, explicitly declare firmware-clobbered registers and memory effects, and reject unsupported results and unknown errors.
Only the fixed physical entry, checked target and matching nonzero index token can reach `CPU_ON64`.
No new method on `dyn Cpu`, no user-facing power interface and no new capability are needed.
A parked WFE loop is powered on. Do not restart it.

### Entry, ownership and publication

1. Reserve three disjoint, page-aligned secondary boot stacks of 16 KiB each inside the reserved image extent below the primary stack. Check symbols, linked bounds, 16-byte SP alignment, frame reservation, and physical entry alignment and executable membership. The linker and PMM must agree on the end of the reserved extent.
2. Initialize the global distributor once with SPIs disabled. Mask the local timer, configure banked priorities and PPI enables and initialize GICC on each CPU. Keep DAIF masked and issue no SGIs. Complete device and normal-memory publication with compiler ordering and DSB SY before each call. QEMU TCG's coherent RAM and lack of a modeled dirty cache permit this sequence here. Revisit cache clean to PoC and secondary cache state for physical hardware.
3. At the distinct physical stub mask DAIF first and preserve x0. Before using memory, verify EL1, full affinity and token agreement, with a hard architectural bound of indices 1–3. Only a coordinator request for a present CPU can supply the matching token. Validate configured membership again before accessing its slot. Select SP_EL1, initialize FP/SIMD and FP controls and install a stackless park vector. Never replay primary constructors. Use PC-relative symbol addresses while low. Program the bootstrap MAIR, TCR and both TTBRs, issue ISB and DSB, invalidate local stage-one translations with completion and ISB, then enable M/C/I and synchronize. Branch high before retiring the low mapping. Use the high stack and high park vector, disable TTBR0 walks, invalidate locally again and synchronize before calling Rust. The high vector cannot reach an ordinary scheduler or syscall handler on a C1 peer.
4. Launch serially. The primary reserves a distinct slot by transitioning Empty to Requested before HVC. The peer claims Requested once, records observed affinity, target, high PC/SP, EL, translation controls and roots, then release-publishes Ready. No peer logs through UART. The primary must both receive success and acquire the correct record, verify its values including slot and stack uniqueness, and collect every configured CPU before dispatch. A peer can finish before HVC returns. Ready peers remain parked and never enter ordinary boot state.
5. Use the architectural counter with a checked nonzero frequency, wrapping elapsed arithmetic and a one-second limit per peer, plus a finite poll bound if the counter stalls. Failed calls, already-on, pending, duplicate, malformed or missing records permanently abort this boot. A terminal failure cannot be cleared by late Ready. Stop making requests, emit one bounded primary diagnostic and park. Never wait on a lock in panic or claim that abort powers peers off. A pre-publication peer fault parks locally and trips the primary deadline.

The following inventory covers the [BSP globals](../../bsp-qemu-virt/src/main.rs) and divergent paths.
T-078 must enforce these restrictions before the first launch.

| Owner | Storage and access |
|---|---|
| Primary only | Replace blanket StaticCell access with private storage that checks the full primary affinity before exposing storage. Keep SCHED, TASK_ARENA, EP_ARENA, IPC_QUEUES, TABLE_A/B, EP_CAP_A/B, USER_TASK_TABLE and FAILCLOSED_TABLE on CPU 0. Preserve the raw switch boundary of [ADR-0021](0021-raw-pointer-scheduler-ipc-bridge.md). |
| Primary task stacks | TASK_A_STACK, TASK_B_STACK, TASK_IDLE_STACK and USER_TASK_STACK remain disjoint, registered once and never reused. A secondary has no route to those contexts. |
| Primary initialized | CPU, CONSOLE, BOOT_NS, MMU and GIC are read only by the primary after initialization. A peer uses its own local register and banked MMIO access. Primary panic uses bounded independent UART access. Peer failures never acquire those globals. |
| Primary transactions | AS_ARENA, BOOTSTRAP_AS, BOOTSTRAP_AS_CAP and BOOTSTRAP_AS_TABLE stay primary-owned. Finish loader, MMU-range and table changes before launch. Embedded image bytes are immutable. The bootstrap roots and shared L2 frames are permanently frozen before publication, even through a copied wrapper. Reject editing their trees or constructing an editable alias. |
| Serialized PMM | Use a scoped, non-reentrant acquire/release exclusion primitive under local IRQ masking. Lock the full scan, claim, counters, hint, zeroing and publication or free operation. Check [backing ownership](0047-frame-provider-ownership-contract.md) before free. Use bounded acquisition with a distinct contention outcome. Never acquire another shared lock, log, park or switch under this guard. Exclusive pre-publication scratch work needs no lock. |
| Core-local and published | Only the named CPU writes its stack and hardware interface. Use atomics for rendezvous and terminal status. Do not expose mutable references to a peer. Use primary-only output after acquire. |
| Measurement | The [perf path](../../bsp-qemu-virt/src/perf_bench.rs) retains its one-core PHASE, EL0_PREV_NS, EL0_ENTRY_COUNT, EL0_ACCUM_NS and immutable BENCH_EL0_IMAGE. Copy measurements use the same single-owner rule. |

Keep compiler ordering around IRQ save and restore. Mask before exclusion, release before exact restore on the same execution context. Never expose a movable mask guard or lend protected storage outside a closure.
A primary-only owner still needs local alias discipline. No local IRQ handler can access it in C1.
The temporary low and permanent high bootstrap mappings share privileged coarse executable RAM blocks.
No untrusted image, new writable user alias, or user control of the secondary entry is introduced.
Reserved ADR-0034 must reopen before any such exposure. Recheck at T-080 and T-082.

### Simulation

| Pre-state | Action | Post-state and observation | Verification obligation |
|---|---|---|---|
| 1. One CPU, no peer slot | Validate count and identity | Local ready, no HVC | T-079 host topology tests and single-core guest |
| 2. Primary prepared | Reserve, publish, request a present peer | Requested, no dispatch | T-078 PMM exclusivity and reservation tests, T-079 entry audit |
| 3. Requested | Peer reaches high Rust before firmware returns | Ready, still waiting for success | T-079 early-ready host test and linked entry/guest audit |
| 4. All responses successful | Acquire and validate all distinct records | Complete, primary may dispatch | T-079 duplicate target and stack controls, 2/4-core guest |
| 5. Last peer late or malformed | Deadline or invalid record wins | Permanent abort, later publication cannot admit dispatch | T-079 timeout race and failed-start tests, bounded guest failure |

### Dependency chain

1. [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md) supplies verified B.2 closure. [T-077](../analysis/tasks/phase-c/T-077-decide-secondary-start-contract.md) supplies the refreshed comparison, review and Acceptance.
2. [T-078](../analysis/tasks/phase-c/T-078-establish-bootstrap-ownership.md) tests allocator contention, exhaustion, wrap, reuse and zeroing, bootstrap exclusions, ownership and nested IRQ restoration on host and under Miri. Keep the one-core feature and performance controls.
3. [T-079](../analysis/tasks/phase-c/T-079-start-secondary-cores.md) verifies the linked entry and GIC split, PSCI failures, actual identification, readiness and bounded failure. Match source, ELF and count for debug and release with console disabled and enabled. Reject duplicate and incomplete traces. [T-080](../analysis/tasks/phase-c/T-080-establish-per-core-task-ownership.md) must replace primary-only assumptions before peer task access.

## Consequences

### Positive

The entry address and stack range are auditable in one ELF. The one-core path keeps its existing syscall and dispatch behavior.

### Negative

Three reserved stacks consume 48 KiB even with one CPU. Measure the PMM delta and keep link-time and runtime reservation checks.
Serial start adds latency for each additional CPU. It bounds the outstanding startup state and leaves the normal scheduler path free of polling.

### Neutral

Physical hardware, CPU hotplug, concurrent scheduling, timer delivery and remote invalidation have separate verification obligations.

## Pros and cons of the options

### Option 1

- Pro — The actual ELF and BSP already use this GIC.
- Con — The topology rule is QEMU-specific and must be checked against each supported emulator.

### Option 2

- Pro — A device tree could describe heterogeneous machines and conduits.
- Con — The current image layout does not guarantee its presence. A new parser and boot ABI need independent validation.

### Option 3

- Pro — Election can handle a platform that releases peers together.
- Con — Powered-off QEMU peers cannot participate and the election requires synchronized storage before ordinary initialization.

## References

- [Arm PSCI, sections 5.6, 5.7 and 6.4](https://documentation-service.arm.com/static/6703a8b8d7e4b739d817e10d), [SMCCC](https://documentation-service.arm.com/static/693ff686d97cf24914cd5b64) and [GICv2](https://documentation-service.arm.com/static/5f8ff21df86e16515cdbfafe)
- QEMU 11.1.1 [conduit selection](https://github.com/qemu/qemu/blob/v11.1.1/hw/arm/virt.c#L2723-L2739), [ELF and PSCI setup](https://github.com/qemu/qemu/blob/v11.1.1/hw/arm/boot.c#L1138-L1208), [PSCI emulation](https://github.com/qemu/qemu/blob/v11.1.1/target/arm/tcg/psci.c#L84-L145)
- QEMU [CPU count](https://github.com/qemu/qemu/blob/v11.1.1/hw/arm/virt.c#L1252-L1278), [GIC register model](https://github.com/qemu/qemu/blob/v11.1.1/hw/intc/arm_gic.c#L895-L902), [FDT capacity](https://github.com/qemu/qemu/blob/v11.1.1/system/device_tree.c#L33-L62) and [ELF allocation bound](https://github.com/qemu/qemu/blob/v11.1.1/hw/arm/boot.c#L851-L870)
- [Boot architecture](../architecture/boot.md), [HAL](../architecture/hal.md), [memory management](../architecture/memory-management.md)
