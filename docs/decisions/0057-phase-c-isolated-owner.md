# 0057 — Claim one isolated memory owner per boot

- **Status:** Accepted
- **Date:** 2026-12-12
- **Deciders:** @cemililik (technical decision delegated to Codex)

## Context

[ADR-0054](0054-shared-translation-completion.md) has one controller, a fixed membership and a single physical inventory. At `fbd2ff2` a software domain ID kept registrations separate, but two independent managers could name the same physical root. Issuing IDs also used an atomic operation with no source-level retry bound. Domain restart has no approved storage or access protocol.

## Decision drivers

- Reject a second manager even if its Rust driver type differs or the first manager was dropped.
- Bound boot work under unsuccessful exclusive stores and distinguish contention from a consumed claim.
- Bind physical reuse to a fresh nonzero generation and explicit detach and sweep completion.

## Considered options

1. Claim a single store for the lifetime of the kernel image.
2. Keep independent stores with a global registry of physical roots and generations.
3. Bound the identity counter alone.

## Decision outcome

Choose option 1. A single non-generic atomic claim lives outside all managers. Bootstrap issues at most 16 weak compare-exchanges. A used claim and exhausted attempts return distinct errors. Nothing releases a successful claim, even on construction failure or drop. Exhaustion means all 16 attempts reported the free state. An observed used state ends retry immediately. Relaxed ordering suffices because the claim provides exclusion only. The existing owner publishes the initialized state. Test-only stores for disjoint simulated machines use separate identities and cannot be constructed in production.

Keep exact registration, root and capability checks. Require the isolated driver to report the actual generation of the constructed space. Reject zero and non-increasing generations within the store. Advance the high-water mark only on committed registration and never wrap.

Resolve the exact live registration, capability and arena object before calling the private driver for retirement. Require all leaves removed and bind the operation to that root, generation and current closed command. The driver must collect every admitted CPU’s empty-root acknowledgement, perform full maintenance and collect the matching post-sweep synchronization reports. Recheck sticky failure before consuming either software identity. A rejected completion preserves the registration. A failure after an irreversible hardware change remains terminal. Preserve the inventory until successful retirement. Return expected PMM errors through the guard before stopping. This adds no new user interface, hardware scope or restart mechanism.

### Simulation

| Step | State before | Operation | State after and observation |
|---|---|---|---|
| 1 | Free | All 16 attempts fail spuriously | No manager issued, bounded error |
| 2 | Free | CPU 0 succeeds, then another claim follows | One manager, second claim rejected even after drop |
| 3 | Manager live | Register zero, then a fresh generation, then duplicate its root | Only the fresh root succeeds |
| 4 | Root live | Attempt retirement without completing detach and sweep | No removal or allocator return |
| 5 | Completed retirement | Reissue the PA with an old then a fresh generation | Old tag rejected, new registration cannot revive the old handle |

### Verification mapping

[T-084](../analysis/tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) maps steps 1–2 to forced claim outcomes and inspection of linked debug and release code. Its isolated host tests cover steps 3–5. The [owner](../../bsp-qemu-virt/src/mmu/shared/owner.rs) and [memory matrix](../../tools/test-memory.py) exercise detach, full sweep and physical reissue under UNSAFE-2026-0049. Check wrong identities and rejected completion without consuming the registration. Check that expected PMM errors propagate past guard release. Fake reports cannot establish hardware completion.

### Dependency chain

1. [T-078](../analysis/tasks/phase-c/T-078-establish-bootstrap-ownership.md) establishes the boot owner.
2. [T-084](../analysis/tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) owns the manager and its driver.
3. [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md) checks the integrated guest, linked code and documentation.

## Consequences

### Positive

Exclusion covers different capability tables without a second shared lock. No process-wide counter can wrap.

### Negative

Spurious exhaustion can stop boot. The fixed workload accepts this cost to bound the wait. A failed owner cannot be replaced without reboot. Dynamic domains require a separately reviewed protocol.

### Neutral

The HAL and shared translation completion sequence remain unchanged. A registration never authorizes physical release by itself.

## Pros and cons of the options

### Option 1

- Pro — Matches the only supported ownership topology and needs one permanent bit of state.
- Con — Prohibits independent stores even for disjoint inventories.

### Option 2

- Pro — Supports independent domains and selective live-root tracking.
- Con — Requires registry capacity, atomic reservation, rollback and reclamation across managers.

### Option 3

- Pro — Preserves the existing API with a small change.
- Con — Cannot prevent two live records referring to the same physical backing.

## References

[Memory architecture](../architecture/memory-management.md), [secondary admission](0050-qemu-secondary-start.md) and [bounded kernel work](../standards/security-review.md).

## Acceptance, 2026-12-12

Independent design reviewer `second_design` requested precise completion and retry semantics at `1957a68` and approved the clarification and task mapping at `9eab2c1`. Accepted under delegated Phase C authority after re-reading. Implementation and integration verification remain separate.
