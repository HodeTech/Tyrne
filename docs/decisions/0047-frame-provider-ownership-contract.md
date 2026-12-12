# 0047 — Frame provider ownership contract

- **Status:** Accepted
- **Date:** 2026-12-12
- **Deciders:** @cemililik

## Context

This ADR supersedes the frame-provider portion of [ADR-0009](0009-mmu-trait.md). The original decision exposed a safe trait and specified zeroed frames in its method documentation. The MMU installs the returned frame into a live translation tree and then reads it as a table. The walker cannot establish initialization, exclusive ownership or lifetime by inspecting a physical address. In-tree production allocation also depends on the physical memory manager having exclusive access to the RAM it manages.

[T-071](../analysis/tasks/phase-b2/T-071-unsafe-contract-hardening.md) makes the proof obligations explicit. It also addresses a separate scheduler boundary where malformed initial stack values currently reach context initialization in release builds.

## Decision drivers

- Make an implementer accountable for the initialization, lifetime and ownership the walker relies on.
- Keep frame allocation callable from safe code once the provider is valid.
- Reject invalid task-stack geometry before writing context or queue state.
- Retain existing single-core allocation, mapping and reclamation behavior.

## Considered options

1. **A — Retain a safe trait and inspect new frames.** The walker would try to verify a provider's claim after receiving a numeric address.
2. **B — Use an unsafe trait and validate the concrete allocator boundaries.** The provider vouches for the backing frame. PMM setup and reclamation impose their own caller contracts.
3. **C — Make allocation an unsafe method on a safe trait.** Each allocation call would have to establish provider correctness.

## Decision outcome

Chosen option: **Option B**.

`FrameProvider` is an `unsafe trait` with a safe `alloc_frame` method. A successful call transfers a live, zero-initialized, page-aligned physical frame with no other live owner or incompatible reference. The frame must be accessible to the consuming MMU. Its backing storage remains valid for as long as the allocation is live. An intermediate table belongs to the address space until that space is destroyed. The provider may never issue an outstanding frame again. A failed allocation returns `None` and transfers nothing. The trait has no reclamation method.

`Pmm::new` is unsafe because numeric alignment and range validation cannot establish ownership of RAM. The caller vouches for writable, addressable backing for every allocatable frame and keeps firmware, live kernel memory and other owners outside the allocation pool. `Pmm::free_frame` is unsafe because a `PhysFrame` identifies a page without proving ownership or the absence of aliases. The caller must own the outstanding allocation and discharge all mappings, pending invalidation and other accesses before returning it. These conditions apply to frames the allocator accepts. Bounds, reservation, allocation-bit and double-free checks remain. The loader reclaims a failing leaf only when the MMU guarantees no commit, and reclaims a previously installed leaf only after unmap and invalidation complete. This refines the allocator API in [ADR-0035](0035-physical-memory-manager.md).

The empty BSP provider always returns `None`. Host fixtures supply exclusively backed zeroed pages with lifetimes covering simulated use. Numeric fake roots may still identify address spaces in tests whose fake MMUs never dereference those roots.

`Scheduler::add_user_task` rejects a null or misaligned kernel stack and a zero or misaligned user stack with distinct typed errors before context initialization or task publication. The caller still proves accepted stack addresses are backed, mapped and usable for the task's lifetime. This preserves the existing capability-binding contract.

### Simulation

| State before | Action | State after | Observable result |
|---|---|---|---|
| Fresh allocatable RAM is exclusively assigned to PMM | Allocate an intermediate frame | Bitmap claims a fully zeroed frame | The walker receives a usable table |
| A new intermediate frame is installed | A later allocation runs out | The partial tree retains the intermediate frame | Mapping fails and the uncommitted leaf remains caller-owned |
| The caller owns an uncommitted leaf | Return it to PMM | Its bit is made available | The next allocation zeroes it before issuing it |
| A caller presents invalid stack geometry | Register an EL0 task | Context, metadata and queue stay unchanged | The scheduler returns the corresponding stack error |

### Dependency chain

1. The implemented physical allocator and translation walker from [T-017](../analysis/tasks/phase-b/T-017-physical-memory-manager.md) and [T-016](../analysis/tasks/phase-b/T-016-mmu-activation.md) supply the existing production allocation path.
2. [T-042](../analysis/tasks/phase-b2/T-042-pmm-defensive-validation.md) provides validated extent arithmetic and allocation bounds. [T-040](../analysis/tasks/phase-b2/T-040-mapperflush-asid-discriminant.md) provides the committed map/unmap and local invalidation behavior.
3. [T-071](../analysis/tasks/phase-b2/T-071-unsafe-contract-hardening.md) implements the contracts, verifies production and fixture providers, adds stack rejection and attaches the audit amendments.

## Consequences

### Positive

- Safe code can allocate through a valid provider.
- Ownership enters at the construction boundary and ends only after validated reclamation with no outstanding use.
- Malformed stack geometry produces diagnosable errors in release builds.

### Negative

- Provider implementations, PMM construction and reclamation must carry explicit safety proofs.
- Host fixtures need real backing or an empty provider when they implement the trait.

### Neutral

- No new allocation or reclamation service is added to the HAL.

## Pros and cons of the options

### Option A

- Pro: The trait signature remains unchanged.
- Con: Reading purported frame contents already requires valid initialized backing and cannot prove ownership.

### Option B

- Pro: The provider owns the proof and the caller receives a usable allocation.
- Con: Existing implementations and PMM lifetime boundaries require an audit.

### Option C

- Pro: Each invocation becomes visible in an unsafe block.
- Con: The caller cannot establish the implementation's backing or initialization from its address alone.

## References

- [ADR-0009 — Mmu HAL trait signature](0009-mmu-trait.md).
- [ADR-0035 — Physical memory manager](0035-physical-memory-manager.md).
- [ADR-0037 — EL0 entry context](0037-el0-entry-context.md).
- [Rust Reference — Unsafe traits and implementations](https://doc.rust-lang.org/reference/unsafe-keyword.html#unsafe-traits).

## Revision notes

- **2026-12-12 — Enforce the MMU side of the memory contract (Accepted).** Step 7 review found that loader reclamation relies on map failure atomicity, unmap identity and completed local invalidation. The original safe-to-implement `Mmu` trait in [ADR-0009](0009-mmu-trait.md) did not express those implementation obligations. `Mmu` is an unsafe trait whose implementations guarantee accurate leaf identity and permissions, stable live root identity, the specified map and unmap effects and token association, and correct local invalidation before return. Existing method signatures and numeric mapping inputs remain. A faithful host fake may track opaque frame identities without using or granting access to host memory.
- **Caller-side memory proof.** An accurate translation identifies the mapping created by the kernel. It cannot independently prove backing, lifetime or aliasing from the numeric frame address. The raw user-copy helpers require callers to establish initialized and accessible pages, disjointness from live kernel buffers, and stable mappings and ownership throughout access. A bound syscall caller carries that proof for its window and selected address space. The empty fallback construction remains safe. Both copy directions still validate the user's range and leaf permissions before accessing bytes. This extends the ownership boundary in [ADR-0038](0038-mmu-translate-and-user-access.md) and [T-066](../analysis/tasks/phase-b2/T-066-bsp-syscall-context-extraction.md).
- **Permanent direct map.** Reclamation removes and invalidates mappings granting access to the prior allocation and ends all prior borrows and uses. The permanent direct map stays installed for allocator access. Its continued existence does not give a previous owner permission to access the page.
- **Conservative invalidation token.** A mapper may request a full local invalidation by issuing a token with no root association. This token cannot take the per-address path for any live root. The existing kernel fallback discharges it after a successful mutation. A root-bound token still names the exact changed address and live root. This supports a host test of recovery without a false root claim.
- **Representable mapping addresses.** QEMU's runtime walker checks the TTBR0 virtual range and the configured physical output width before indexing tables or encoding a new leaf. It validates against the active 48-bit TTBR0 and 40-bit IPS configuration. Local VAE1 encodes VA bits 55–12 with TTL and ASID zero. These are the existing hardware geometry and invalidation regime under [ADR-0027](0027-kernel-virtual-memory-layout.md). See the [Arm TCR_EL1 reference](https://support.arm.com/documentation/ddi0601/2024-06/AArch64-Registers/TCR-EL1--Translation-Control-Register--EL1-).
