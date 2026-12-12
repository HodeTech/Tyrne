# 0046 — Compile-time checks for layouts shared with assembly

- **Status:** Proposed
- **Date:** 2026-12-12
- **Deciders:** @cemililik

## Context

Exception and syscall assembly saves registers into memory that Rust interprets as `TrapFrame` and `SyscallTrapFrame`. At the preflight revision, both frame types have a compile-time size check. That check cannot detect rearranged fields that preserve the total size. The context-switch implementation in `bsp-qemu-virt/src/cpu.rs` already pins individual offsets, giving [T-070](../analysis/tasks/phase-b2/T-070-trap-frame-offset-assertions.md) an established pattern to apply and a concrete rule to document.

## Decision drivers

- Detect Rust layout drift before a guest boots, including field reordering with an unchanged frame size.
- Keep the assembly layout and each Rust check independently readable by a reviewer.
- Preserve the current frame ABI and avoid runtime overhead, new tooling or an `unsafe` expansion.

## Considered options

1. **A — Keep size checks and review field offsets manually.** Verify offsets as part of every review and rely on runtime smoke for integration.
2. **B — Assert size and field offsets at compile time.** Use literal values from the documented assembly layout beside the matching Rust type.
3. **C — Generate Rust and assembly layout definitions.** Use a shared specification and a build-time generator for both sides.

## Decision outcome

Proposed choice: **Option B**. A `#[repr(C)]` Rust layout with fixed offsets in hand-written assembly or `naked_asm!` must have a compile-time `size_of` check and an `offset_of!` assertion for every field. Expected offsets come from the documented assembly layout independently of the Rust declaration. When assembly supplies the storage for the Rust type, also assert that the assembly-guaranteed storage alignment satisfies `align_of::<T>()`. Review checks that the assembly instructions and their layout description agree and verifies initialization and access invariants separately. The checks constrain Rust layout drift and add no runtime code. [T-070](../analysis/tasks/phase-b2/T-070-trap-frame-offset-assertions.md) applies the rule to the IRQ and syscall frames, adds the unsafe-policy subsection, and records the associated audit amendments. The context-switch layout is the existing size-and-offset exemplar.

### Simulation

Not applicable — this decision sets a compile-time layout rule. The existing exception and syscall state transitions stay specified in their own records.

### Dependency chain

1. [ADR-0020](0020-cpu-trait-v2-context-switch.md) and [ADR-0030](0030-syscall-abi.md) establish the existing context-switch and syscall boundaries.
2. On Acceptance, reconcile [T-070](../analysis/tasks/phase-b2/T-070-trap-frame-offset-assertions.md)'s ADR requirement and wording about the standard's approval order. T-070 then adds the compile-time checks and updates the assembly notes, audit records and unsafe standard. The standard references this decision. Its isolated compile-rejection check changes an expected offset without changing frame size. The ordinary QEMU smoke covers the unchanged guest path.
3. [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md) includes the layout change in the consolidated security and regression evidence.

## Consequences

### Positive

- An incorrect offset becomes a build error even when the total size still matches.
- Reviewers can compare each literal with the assembly layout without interpreting a generator.

### Negative

- Intentional frame changes update two representations. The compile-time checks catch Rust drift and independent review must still compare literals with actual assembly loads and stores.

### Neutral

- Frame ABI, exception behavior and runtime cost stay as specified by the existing contracts.

## Pros and cons of the options

### Option A — Size and manual review

- Pro: The smallest amount of compile-time assertion code.
- Con: Same-size layout drift can survive both the build and smoke runs that exercise only a subset of saved registers.

### Option B — Size and field offsets

- Pro: Enforces the existing layout mechanically, using the pinned compiler and standard Rust macros.
- Con: Literal updates remain necessary for legitimate ABI changes.

### Option C — Generate both sides

- Pro: One definition can reduce duplicate edits if the number or variability of layouts grows.
- Con: Introduces a build-time generator and a new source format for a small, stable set of layouts. It would still need independent validation against the assembly ABI.

## References

- [Unsafe policy](../standards/unsafe-policy.md) and [BSP boot checklist](../standards/bsp-boot-checklist.md).
- [Exception architecture](../architecture/exceptions.md) and [BSP vector source](../../bsp-qemu-virt/src/vectors.s).
