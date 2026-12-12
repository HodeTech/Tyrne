# 0050 — Secondary startup and bootstrap ownership on QEMU virt

- **Status:** Superseded by 0055 (cooperative IRQ unmask only)
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase C technical decision delegated to Codex)

> **Partially superseded by [ADR-0055](0055-cooperative-interrupt-mask.md) (2026-12-12).** The original step 6 unmask and the subsequent permission for primary IRQ-handler access do not apply to cooperative dispatch or idle. Admission, masked peers and the accepted arbitration refinement remain in force.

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
Read the count after the high MMIO alias is active and before PMM initialization, the MMU range regression or the perf branch.
Keep `perf-bench` and the isolated MMU range fixture single-core, rejecting an incompatible count before entering their special paths.
Use the explicit board arguments for SMP smoke and the interactive runner. Retain the equivalent legacy single-core invocation, including the Cargo runner.
Record QEMU versions with the results. The reference emulator is 11.1.1. Qualify CI's installed version with the guest tests instead of assuming parity.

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
2. Finish primary loader and object initialization under DAIF masking. Initialize the global distributor once with SPIs disabled. Mask the local timer, disable PPIs, configure banked priorities and initialize GICC on each CPU. Keep DAIF masked and issue no SGIs. Complete device and normal-memory publication with compiler ordering and DSB SY before each call. QEMU TCG's coherent RAM and lack of a modeled dirty cache permit this sequence here. Revisit cache clean to PoC and secondary cache state for physical hardware.
3. Launch serially. Initialize the one-shot static slot array before any request. Only the primary transitions Empty to Requested with release ordering before HVC. Release-publish configuration before the first request. Keep the slot and its stack reserved for the boot lifetime. Only a coordinator request for a present CPU can supply the matching token. Never recycle or reissue a token.
4. At the distinct physical stub mask DAIF first, preserve x0 and install a 2 KiB aligned stackless park vector with ISB before FP or translation setup. Before using data memory, verify EL1, full affinity and token agreement, with a hard architectural bound of indices 1–3. Select SP_EL1 without any stack access. Initialize FP/SIMD and FP controls. Use PC-relative symbol addresses while low. Program MAIR_EL1_VALUE, TCR_EL1_VALUE_HIGH_HALF (EPD0 and EPD1 clear) and both physical bootstrap TTBRs, issue ISB and DSB, invalidate local stage-one translations with completion and ISB, then enable M/C/I and synchronize. Branch high before retiring the low mapping. Install the high park vector with ISB, set EPD0 and clear TTBR0, invalidate locally again with completion and synchronize. No stack access occurs while changing aliases. Never replay primary constructors.
5. Still stackless, load the published configured count with acquire ordering through the Normal inner-shareable high mapping. Check membership before indexing. Acquire the slot with a bounded exclusive transition from Requested to Entering. Use an assembly-pinned atomic word with verified stride and alignment. On a failed claim, atomically change Starting to Aborted before parking without a stack write, Rust call or payload access. Serialize this decision against the primary's final compare-exchange on that same word. A duplicate observed after Complete must park without altering completed records. A rejected entry before shared access cannot produce the required Ready and the primary times out. Only the winner installs its own high SP, calls Rust, initializes its banked interface, writes the observed affinity, target, high PC/SP, EL, translation controls and roots, then release-publishes Ready in a final assembly tail. Perform no further stack, Rust, MMIO or payload access after that release. Fall through directly to the named park. No peer logs through UART. The primary reads the immutable record only after acquire. The peer may finish before HVC returns.
6. Require success and the correct record for every configured CPU, including the primary's own measured state. Check distinct targets, stacks, affinity, EL1 and actual translation registers. Keep the peer in a named masked WFE loop. No C1 peer can reach the ordinary exception, scheduler or syscall paths. Only after validating all records may the primary commit Starting to Complete atomically and perform the ordinary DAIF.I unmask before dispatch. Preserve the existing one-core unmask and dispatch gate with zero peer requests.
7. Start timing immediately before CPU_ON. Check expiry after observing the record and before admission. Expiry wins even when the record is ready. The independent host deadline also covers a non-returning HVC. Use the architectural counter with a checked nonzero frequency, wrapping elapsed arithmetic and a one-second limit per peer, plus a finite poll bound if the counter stalls. Failed calls, already-on, pending, duplicate, malformed or missing records permanently abort this boot. Failure competes with completion on the same atomic phase word. A late Ready cannot clear Aborted or enable dispatch. Stop making requests, emit one fixed primary diagnostic under a finite UART budget and park. Peer synchronous traps use the stackless park vector. A peer Rust panic parks without touching the primary UART or locks. A fault before publication trips the primary deadline. Primary startup faults never wait for peers. Use a nonrecursive trap park during startup calls even if this loses the diagnostic. Parking does not power off a CPU.

The following inventory covers the [BSP globals](../../bsp-qemu-virt/src/main.rs) and divergent paths.
T-078 must enforce these restrictions before the first launch.

| Owner | Storage and access |
|---|---|
| Primary only | Replace blanket StaticCell access with private storage that checks the full primary affinity before exposing storage. Restrict initialization to a single write. Require an initialized state on access, and enforce exclusivity with bounded borrow scopes or an audited raw protocol at the switch boundary. Keep SCHED, TASK_ARENA, EP_ARENA, IPC_QUEUES, TABLE_A/B, EP_CAP_A/B, USER_TASK_TABLE and FAILCLOSED_TABLE on CPU 0. Preserve the raw switch boundary of [ADR-0021](0021-raw-pointer-scheduler-ipc-bridge.md). |
| Primary task stacks | TASK_A_STACK, TASK_B_STACK, TASK_IDLE_STACK and USER_TASK_STACK remain disjoint, registered once and never reused. A secondary has no route to those contexts. |
| Primary initialized | CPU, CONSOLE, BOOT_NS, MMU and GIC are read only by the primary after initialization. A peer uses its own local register and banked MMIO access. Primary panic uses bounded independent UART access. Peer failures never acquire those globals. |
| Primary transactions | AS_ARENA, BOOTSTRAP_AS, BOOTSTRAP_AS_CAP and BOOTSTRAP_AS_TABLE stay primary-owned. Finish loader, MMU-range and table changes before launch. Embedded image bytes are immutable. The bootstrap roots and shared L2 frames are permanently frozen before publication, even through a copied wrapper. Reject editing their trees or constructing an editable alias. |
| Serialized PMM | Use a scoped, non-reentrant acquire/release exclusion primitive under local IRQ masking. Lock the full scan, claim, counters, hint, zeroing and publication or free operation. Check [backing ownership](0047-frame-provider-ownership-contract.md) before free. Acquire outside the provider call with a distinct bounded contention outcome. Only after acquisition may the existing FrameProvider return None for exhaustion. Preserve rollback under the same owner. Never acquire another shared lock, log, park or switch under this guard. Exclusive pre-publication scratch work needs no lock. |
| Core-local and published | Only the named CPU writes its stack and hardware interface. Use atomics for rendezvous and terminal status. Do not expose mutable references to a peer. Use primary-only output after acquire. |
| Measurement | The [perf path](../../bsp-qemu-virt/src/perf_bench.rs) retains its one-core PHASE, EL0_PREV_NS, EL0_ENTRY_COUNT, EL0_ACCUM_NS and immutable BENCH_EL0_IMAGE. Copy measurements use the same single-owner rule. |

Keep compiler ordering around IRQ save and restore. Mask before exclusion, release before exact restore on the same execution context. Never expose a movable mask guard or lend protected storage outside a closure.
A primary-only owner still needs local alias discipline. After admission the primary IRQ handler may read the published GIC handle. No local IRQ may borrow PMM, scheduler, IPC or task state in C1.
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
2. [T-078](../analysis/tasks/phase-c/T-078-establish-bootstrap-ownership.md) tests allocator contention, exhaustion, wrap, reuse and zeroing, bootstrap exclusions, ownership and nested IRQ restoration on host and under Miri. Exercise rejected nested borrows and attempts to edit through a copied bootstrap root. Keep the one-core feature and performance controls.
3. [T-079](../analysis/tasks/phase-c/T-079-start-secondary-cores.md) verifies the linked entry and GIC split, PSCI failures, actual identification, readiness and bounded failure. Match source, ELF and count for debug and release with console disabled and enabled. Reject duplicate and incomplete traces. Check early Ready followed by firmware error, a stalled counter and late Ready after abort in host tests. Verify the stackless claim, stack bounds and entry order in both linked profiles. Demonstrate that an invalid token or startup trap parks without dispatch in a guest control.
   Bound the host independently of the guest deadline. Use stopped QMP vCPU state or equivalent instruction tracing to check peer PCs in the linked success or failure loops after the marker, with power state checked independently of the saved PC. Use PSCI affinity after readiness for the powered-on witness. A reset property or halted bit alone cannot prove it. Distinguish CPU 0 HVCs handled as PSCI from unexpected traps and retain the two ordinary EL0 SVCs. Reject early emulator exit and forged Ready without a parked peer. [T-080](../analysis/tasks/phase-c/T-080-establish-per-core-task-ownership.md) must replace primary-only assumptions before peer task access.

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

## Accepted bounded arbitration refinement (T-079, 2026-12-12)

Independent technical reviewers `start_r1_security` and `start_r1_code` approved the refinement in `1044a7f`. Accepted under the delegated authority in ADR-0049.

On Cortex-A72 the strong compare-exchange in `1870b50` emits a potentially unbounded exclusive loop, including on the admission path. Retrying for a fixed number of attempts then skipping an abort could admit a duplicate. Refine steps 5–7 above as follows.

- Only CPU 0 writes configured count, requests (before CPU_ON) and terminal phase. Use single-copy atomic publication after checking the previous state. Until the request no other CPU can legally write a slot. Keep the bounded exclusive claim of Requested, with at most 16 attempts.
- Give a failed claim a separate sticky rejection word. Every losing entry performs a single release store of the same rejection value before parking. No entry clears it or writes another CPU's payload. Check rejection while polling and before authorizing each request. An already authorized request may overlap a concurrent rejection.
- After all other checks the primary's last acquire of that word decides admission. In the word's coherence order, rejection before this point prevents Complete. A rejection ordered later cannot revoke the decision or modify a completed record. The primary alone publishes its result to the terminal phase with release ordering. Invalid input, timeout and repeated admission cannot turn a failed boot into success.
- Exercise duplicate rejection during polling, between the last poll and admission, and after completion. Inspect linked code for the bounded claim, single rejection store and lack of strong exclusives in the coordinator. This preserves the public success and failure contract and replaces the shared phase CAS in the original decision.

**Review provenance amendment, 2026-12-12.** The original T-079 refinement above records R1. The fresh start_r2_code, start_r2_evidence and start_r2_security review covered `1e40745` with verification through `58cb8d1`. See [startup code and evidence](../analysis/reviews/code-reviews/2026-12-12-phase-c-startup.md) and [the separate checklist](../analysis/reviews/security-reviews/2026-12-12-phase-c-startup.md).
