# Memory management

Tyrne boots through temporary identity translation, migrates the EL1 kernel to shared privileged TTBR1, and activates per-task low TTBR0 roots for execution. This chapter describes that live layout, descriptor/flush contracts, the PMM, AddressSpace objects and trusted loader composition. Physical ownership, complete reclamation, kernel section permissions and hostile fault recovery remain separate work.

> **Last verified against:** 2026-12-12; source c9f97e28c20399f2e90ebbfde4af521801da0604; owner [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md).

## Context

[ADR-0009](../decisions/0009-mmu-trait.md) defines the MMU trait; [ADR-0027](../decisions/0027-kernel-virtual-memory-layout.md) defines bootstrap translation; [ADR-0033](../decisions/0033-kernel-high-half-migration.md) and its dated riders define the realized high half. [ADR-0035](../decisions/0035-physical-memory-manager.md), [ADR-0028](../decisions/0028-address-space-data-structure.md), [ADR-0029](../decisions/0029-initial-userspace-image-format.md) and [ADR-0038](../decisions/0038-mmu-translate-and-user-access.md) govern allocation, AS objects, image loading and user-copy translation. These decisions and actual implementation control this synthesis; old identity-only descriptions apply only to bootstrap.

## Design

### Why a memory-management chapter

Hardware translation is one part of a [capability](../glossary.md) boundary. Current trusted kernel APIs create and map AS objects; no MemoryRegion capability syscall or fault-supervisor service is implemented. Turning translation on can fault before ordinary recovery is available. The [ADR-0027 simulation](../decisions/0027-kernel-virtual-memory-layout.md#simulation) and [boot migration](boot.md#high-half-migration-t-022--adr-0033) describe the crossing rather than treating vector installation as a guarantee that every bad mapping is recoverable.

### Current layout and bootstrap identity translation

Both regimes use 48-bit VA, a 4 KiB granule and four levels. BSP bootstrap uses 2-MiB L2 blocks; ordinary new AS mappings use 4-KiB L3 pages. Low identity translation is temporary. Shared TTBR1 remains active after migration; selected Task roots occupy TTBR0.

The bootstrap low and high paths share the same physical L2 descriptors, while the EL0 image has separate user page tables.

```mermaid
flowchart TB
    T0[TTBR0 selected task root] --> U[EL0 USER pages or EL1 empty L0]
    T1[TTBR1 shared high root] --> H[High L0/L1]
    H --> L2[Shared bootstrap L2 tables]
    L[Temporary low L0/L1] --> L2
    L2 --> R[128 MiB kernel/RAM blocks]
    L2 --> D[GIC / UART device blocks]
```

Seven pre-zeroed frames (28 KiB) are reserved **inside `.bss`**. Four serve the low L0/L1/two L2, two serve the high L0/L1 and the final frame is the empty L0. `__boot_pt_*` symbols name them; `.boot_pt` is not a separate output section. No allocator is needed to enable bootstrap translation. The high L0 entry is 511; high L1 entries 508/509 reach the shared device/RAM L2 tables.

### Identity ranges

These are bootstrap PA spans; the same spans are subsequently reached at high offset + PA. Ranges are half-open.

| Span | Mapping | Count / access |
|------|---------|----------------|
| `0x0800_0000..0x0900_0000` | GIC device window | Eight 2-MiB blocks, privileged RW, PXN/UXN. |
| `0x0900_0000..0x0920_0000` | UART-containing device block | One 2-MiB block; actual PL011 starts at `0x0900_0000`. |
| `0x4000_0000..0x4800_0000` | Normal cached RAM/kernel | 64 blocks, privileged RW/executable, USER clear. |

Kernel RAM is RWX-equivalent; per-section W^X is reserved as ADR-0034 in the [index](../decisions/README.md). For an existing block, the live mapper returns AlreadyMapped from `map`, and BlockMapped from `unmap` or `translate`; it does not automatically split bootstrap blocks into 512 pages. [T-041](../analysis/tasks/phase-b2/T-041-blockmappedmmu-already-mapped.md) owns reconciliation of the older fake with this real-map contract. User image RX and stack RW-NX are separate mappings, not a retrofit of kernel section permissions.

### `MAIR_EL1` attribute encoding

MAIR index 0 is `0x00` device-nGnRnE; index 1 is `0xFF` normal inner/outer write-back cached memory. DEVICE selects index 0; other mappings select index 1. The remaining indices are not a current cache-mode API. RAM descriptors use inner shareability; device descriptors use nonshareable attributes.

### `TCR_EL1` configuration

| Field | Current setting / transition |
|-------|------------------------------|
| T0SZ / T1SZ | 16 / 16: two 48-bit regimes. |
| TG0 / TG1 | `00` / `10`: 4 KiB granules. |
| IRGN/ORGN, SH | Write-back/write-allocate, inner-shareable walks for both regimes. |
| IPS | `010`: 40-bit physical-address encoding, distinct from the direct-map window limit. |
| AS | 0: 8-bit ASID field; current activation uses ASID 0. |
| EPD0 / EPD1 | Bootstrap `(0,1)` → both on `(0,0)` → low off `(1,0)` → selected-task low on `(0,0)`. |

The uniform `0xFFFF_FFFF_0000_0000` offset maps kernel PA `0x4008_0000` at `0xFFFF_FFFF_4008_0000`. Helpers guard the low-4-GiB physical window on the bare-metal build; a larger physical range needs a revised BSP layout, even though TCR's PA encoding is wider. On host builds the offset is zero for real host-backed tests.

### Page-table entry encoding

Pure [`vmsav8` helpers](../../hal/src/mmu/vmsav8.rs) encode table/block/page descriptors and decode translated leaf permissions. L2 blocks use 2-MiB-aligned output PAs; L3 pages use 4-KiB-aligned PAs. Valid/type, AttrIndx, AF and shareability select the appropriate descriptor form.

| Mapping | AP | PXN / UXN |
|---------|----|-----------|
| Privileged RW, not executable | `00` | 1 / 1 |
| Privileged RO, not executable | `10` | 1 / 1 |
| Privileged executable RAM | `00` or `10`, according to WRITE | 0 / 1 |
| USER RW, not executable | `01` | 1 / 1 |
| USER RO executable image | `11` | 1 / 0 |
| DEVICE | According to USER/WRITE flags | 1 / 1 regardless of EXECUTE. |

Read permission is implicit. nG is cleared for GLOBAL and set otherwise; not every mapping is global. AF is set when mapping. NS-bit encoding alone is not a TrustZone/secure-EL1 guarantee. Encoder tests live in the HAL, not a fabricated host-built BSP test module. The trusted map API can accept combinations the current loader never uses; these flags do not enforce physical ownership or a global W^X policy.

### The `MapperFlush` flush-token discipline

`map` returns a [`MapperFlush`](../glossary.md#mapperflush) on success. A successful `unmap` returns the token and removed frame. A root-bound token holds the changed VA and live target root. `flush(mmu, target)` uses the shared ASID 0 to invalidate at least that VA on the current core when roots match. The issuing driver completes its entire scope, including all C5 synchronization reports for a shared edit. It returns a pending token for a root mismatch or a rootless token requiring full invalidation.

The capability wrappers keep the target live and discharge the token before returning. If the HAL returns a token for another root or requires full invalidation after committing a mutation, the wrapper performs a full invalidation with that same driver. Returning a map error at that point would allow a caller to recycle a frame that is already mapped. See [ADR-0009](../decisions/0009-mmu-trait.md#revision-notes).

A bulk operation can use `ignore()` for each token and perform a single full invalidation across the minting driver’s scope before relying on changed mappings or releasing frames. Review still checks the MMU instance, token lifetime, and bulk ordering. Keep tokens within the current lifetime of their root. Phase C C1 gates secondary startup on exclusive mutation of each address space. C5 requires a closed writer, drained accesses and completed broadcast invalidation before isolated backing can be reused.

The mapper allocates intermediate tables through a kernel `FrameProvider`, returns typed failures and keeps existing roots and intermediate tables after leaf unmap. [ADR-0047](../decisions/0047-frame-provider-ownership-contract.md) assigns initialized backing and frame ownership to the provider contract. PMM setup requires exclusive ownership of the unreserved direct-mapped RAM, and reclamation requires all uses and invalidations to complete.

### Boot-time MMU activation sequence

1. Reset establishes EL1, masked DAIF, a stack and zeroed BSS.
2. `kernel_entry` emits low UART diagnostics and installs the low vector address before identity MMU activation.
3. BSP builds low tables, programs translation attributes/registers and enables MMU/caches with required barriers.
4. Build/install high root, enable TTBR1, rebase SP/VBAR and branch PC high.
5. Null/disable TTBR0 and invalidate; construct high console/CPU and capture the elapsed-time origin.
6. Initialize PMM/AS/loader, then GIC/timer support and task bindings; scheduler activation installs the selected root before execution.

A low UART access already occurs before MMU enable. The boot timestamp occurs after high-half hardware construction, not at reset. The table/console mapping must itself work for an exception diagnostic to succeed; no numeric recoverability percentage is asserted.

### Failure-mode inventory

Bad translation registers/descriptors can fault instruction fetch, stack or MMIO. Compatibility non-SVC faults panic the kernel. Pinned execution requests terminal stop. Missing vector or console mappings can preclude diagnosis. Fresh smoke validates the composed trusted boot path, not all descriptor failures, arbitrary PA grants or hardware break-before-make behavior.

## Frame allocation discipline

[`Pmm<N,R>`](../../kernel/src/mm/pmm.rs), delivered by [T-017](../analysis/tasks/phase-b/T-017-physical-memory-manager.md), is a bitmap allocator with a hint and cached reserved spans. QEMU configures `N=4096`, `R=8`, 32,768 frames across 128 MiB. It reserves pre-image RAM and kernel-through-bootstrap-stack storage, including BSS/static stacks and all seven table frames. A successful allocation zeroes the full frame. `PhysFrame` construction enforces page alignment before the call; `free_frame` checks the managed extent, reserved ranges and allocation bit.

Initialization runs high after TTBR0 is disabled. [`phys_to_kernel_va`](../../hal/src/mmu/mod.rs) and [`phys_frame_kernel_ptr`](../../kernel/src/mm/mod.rs) are realized helpers, delivered by [T-022](../analysis/tasks/phase-b/T-022-high-half-kernel-mapping.md) under ADR-0033. PMM zero-fill and loader copy route physical frames through the high direct map. The **2026-05-30 Amendments of UNSAFE-2026-0026 and UNSAFE-2026-0027** in the [audit log](../audits/unsafe-log.md) record these address-regime changes; they are not future placeholders.

**Historical evidence (2026-05-14).** T-019-era `tyrne: image loaded (...)` output described the then-placeholder image and first PMM/AS/map composition. That banner is absent today. [Fresh retained debug/release evidence](../analysis/reports/2026-10-13-t045-architecture-verification.md) instead shows real hello/exit, with 175 debug versus 170 release reserved frames at those exact builds. These values and bootstrap-root addresses vary with layout/profile, not the allocator contract.

After exclusive setup, [IrqLock](../../kernel/src/sync.rs) masks local interrupts before attempting acquisition. An observed owner fails immediately. Lost reservations permit at most eight total attempts. A busy owner prevents entry and remains distinct from allocation exhaustion. The loader retains the lock through allocation, zeroing, mapping and rollback. Release precedes mask restoration. A free also requires the last-use proof in [ADR-0047](../decisions/0047-frame-provider-ownership-contract.md). The shared bootstrap L2 tables and both roots are permanently reserved. A physical-range check rejects editing a frozen root through any copy or mapping a protected table as a leaf. Fresh editable roots own independent children.

## Address-space objects

[`AddressSpace<M>` and its eight-slot arena](../../kernel/src/mm/address_space.rs) wrap BSP root state in generation-checked handles. Slot zero wraps the already populated **low bootstrap root**, even after that root has been retired; it is not TTBR1's high root. EL1 A/B/idle use the protected empty L0 instead. The bootstrap handle identifies that policy. Hello's separately created root maps its user image/stack; shared TTBR1 keeps privileged code reachable across swaps.

`cap_create_address_space` resolves an AddressSpace parent, checks DERIVE, narrowed rights, depth, arena and table capacity **before** root allocation. It creates/wraps the zeroed root, allocates the AS slot and derives a child cap. This is not insert_root and does not have the old capacity-after-allocation leak. It still trusts generic derivation's new-object correlation.

`cap_map`/`cap_unmap` resolve kind/live AS and call the HAL. They do not check MAP/UNMAP rights or PA ownership. These trusted internal helpers are absent from v1 EL0 dispatch; [Phase E](../roadmap/phases/phase-e.md) must harden them with the relevant untrusted exposure.

Task creation stores an AS handle; scheduler registration separately records it and invokes activation before switching. [Task loader](task-loader.md) validates span/budget/source overlap, uses fresh image RX/stack RW-NX frames and returns a committed leaf on rollback only after successful unmap and invalidation. A failed unmap retains its mapped leaf. Root/intermediate-table/AS-slot leaks remain, and task exit does not destroy these resources. High-half helpers solve addressing, not lifecycle reclamation.

## TLB-invalidation scope

[ADR-0051](../decisions/0051-pinned-core-state.md) uses a permanent empty low root between private ASID-0 roots. With all masks set, CPU 0 drains accesses, installs the empty L0, synchronizes, issues local VMALLE1 and completes DSB ISH and ISB before installing the selected root and clearing EPD0. The common writer checks TTBR0 and TCR. The isolated range test alternates actual reads at the same VA in two roots and verifies denial under the empty root.

Ordinary BSP instances share a one-way edit seal. Ordinary mapping requires primary boot ownership before admission or perf dispatch. The populated-root constructor accepts only the two reserved bootstrap roots. An isolated registration identifies its domain and root. Only detached construction can allocate intermediate tables. An installed tree edit must find its path and validate the inventoried leaf before removal. C5 uses the admitted controller and closed edit protocol after masked setup release. Loader and range rollback run before sealing. A partial load failure ends the boot with residual objects quarantined. No published task frame returns to the allocator. Ordinary per-address invalidation uses VAE1 with completion barriers. [T-084](../analysis/tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) owns synchronization and completion for shared mutation and reuse.

## Page-fault path

Both kernel and non-SVC EL0 synchronous faults reach panic-class handling. No demand population, COW, TaskFault delivery or supervisor restart is implemented. ADR-0030 is already filed for syscalls and does not secretly provide those mechanisms. Fault supervision/lifecycle remain [Phase E](../roadmap/phases/phase-e.md) work; hardware permission/trap correctness remains [Phase D](../roadmap/phases/phase-d.md).

## Invariants

- Bootstrap table reservations are aligned and zeroed before activation. Kernel PC, SP and VBAR are high before disabling TTBR0 walks and clearing stale translations. The low bootstrap root is reserved for initial migration on each CPU. Steady-state EL1 tasks run with an empty low root.
- Trusted USER mappings are separate from privileged TTBR1; current activation flushes ASID-0 translations before task execution.
- PMM allocation excludes configured reservations and zeroes returned frames under exclusive ownership contract.
- AS creation checks authority/depth/capacity before root allocation; map/unmap's narrower current enforcement is explicit.
- Mapping mutation needs an intentional flush decision; successful smoke is not a substitute for reviewing that obligation.

## Trade-offs

Shared L2 bootstrap blocks keep tables small while leaving kernel RAM permissions coarse. ASID-0 full invalidation avoids ASID lifecycle complexity at a switching cost. Fixed PMM/AS bounds and trusted loading simplify bring-up, without general task teardown or arbitrary physical grants. The single offset is concrete and auditable but limits future physical layouts.

## Open questions

C1 peers reuse the frozen bootstrap trees for migration, then retire TTBR0 and park. See [ADR-0050](../decisions/0050-qemu-secondary-start.md). Preemptive users remain pinned, with separate low roots.

Physical ownership/derive correlation, AS/object destruction and hostile fault handling precede untrusted memory services. Kernel section permissions, hardware break-before-make/cache maintenance and trap state require their dedicated Phase D work. Selective shootdown and multiple ASIDs remain possible optimizations. The shared case below deliberately pays for a full sweep.

## Cross-references

- [MMU trait and helpers](../../hal/src/mmu/mod.rs), [descriptor encoders/tests](../../hal/src/mmu/vmsav8.rs).
- [BSP mapper](../../bsp-qemu-virt/src/mmu.rs), [bootstrap](../../bsp-qemu-virt/src/mmu_bootstrap.rs), [linker](../../bsp-qemu-virt/linker.ld).
- [Boot](boot.md), [HAL](hal.md), [exceptions](exceptions.md), [scheduler](scheduler.md), [security model](security-model.md).

## C3 owner-only activation

The [preemptive BSP](../../bsp-qemu-virt/src/preempt.rs) retains the frozen Task and AS arenas, management table, roots, code, stacks and private capability tables for the entire boot. The largest workload has six disjoint user roots. A sealed registration is the only additional input accepted by the local run-mode activation path. It requires the matching admitted affinity and complete TTBR0/TCR readback. A root change uses the existing empty L0 interval with VMALLE1. No peer changes descriptors or reclaims backing. Full running identity and exclusive local access last through dispatch. The cooperative and perf paths keep primary-only activation.

## Shared translation completion

[ADR-0054](../decisions/0054-shared-translation-completion.md) defines the opt-in `memory-check` interval before any C4 user or IRQ. The [controller](../../bsp-qemu-virt/src/mmu/shared/owner.rs) on CPU 0 retains two isolated seven-page inventories at peak. Each has an L0, three intermediate tables and three initialized data pages. It transfers table backing only once per allocation. Construction uses detached zeroed storage. Only data leaves on existing paths change while a root may be installed.

All admitted CPUs are members until the end. The [gate](../../bsp-qemu-virt/src/rendezvous.rs) publishes one operation at a time. Closing entry never cancels an active lease. CPU 0 waits for each owner's exact report after the last access, including a pending TTBR0 switch or direct read in the second pass of a copy. Only this closed set allows mutation. The [driver](../../bsp-qemu-virt/src/mmu/shared.rs) checks the physical owner, current epoch, PA and allocation generation on the common paths. Ordinary activation, walks and edits cannot use these identities.

Each break, make or full sweep orders stores with DSB ISH, invalidates all EL1 translations with VMALLE1IS on SMP or VMALLE1 locally on UP, then completes DSB ISH and ISB. Each member synchronizes and reports before the next operation. Single-address and fallback invalidations have the same scope. [Batched removal](../../kernel/src/mm/address_space/isolated.rs) ignores the two live tokens only until the common sweep, even after a partial commit. Ordinary loader rollback and range batches stay before publication.

The [isolated manager](../../kernel/src/mm/address_space/isolated.rs) binds a registration to its issuing domain, physical root, nonzero allocation generation and capability and arena generations. The host test `isolated_registration_cannot_cross_domains` rejects another simulated machine’s identity even when the numeric root and slots coincide. The [BSP owner](../../bsp-qemu-virt/src/mmu/shared/owner.rs) has the only production store. Construction checks every word of the fresh root before consuming a private, non-copyable witness. A populated host candidate cannot advance the generation or enter the arena. [ADR-0057](../decisions/0057-phase-c-isolated-owner.md) limits its boot claim to 16 weak attempts. Neither drop nor failure releases the claim. A second manager, domain restart and generation reuse are unsupported.

Retirement checks an empty leaf inventory before the isolated driver verifies the exact closed command, detaches every participant and completes a synchronized sweep. Ordinary local invalidation alone cannot discharge shared work. Only the inventory owner releases frames, and expected allocator errors pass out of the lock before terminal handling. The QEMU mapper rejects user device mappings. The user copier verifies that each physical frame fits the direct map before conversion.
