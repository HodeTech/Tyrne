# 0048 — Preserve AArch64 floating-point state across returning SVCs

- **Status:** Accepted
- **Date:** 2026-12-12
- **Deciders:** @cemililik (Phase B.2 technical decision delegated to the implementing agent)

## Context

The integrated review of [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md) found compiler-generated SIMD writes in the ordinary release syscall handler, including before syscall-number decoding. The existing trampoline restores GPRs and PSTATE, while the SDK's returning inline SVC assumes its undeclared vector registers survive. The pre-bridge release ELF has the same mismatch. The scalar hello guest supplies no direct register-preservation proof.

Boot enables EL0 and EL1 FP/SIMD. The AAPCS64 permits use of the vector file and preserves only the low 64 bits of v8–v15 across a procedure call. Fix the synchronous syscall contract at the exception boundary for both SDK and direct callers.

## Decision drivers

- Preserve the caller's full v1 FP/SIMD state on returning SVCs, including errors, without exposing transient EL1 values.
- Keep the 272-byte Rust-facing general-register frame and register result encoding.
- Bound the extra kernel stack use and measure the fixed cost in matched builds.

## Considered options

1. Declare vector clobbers in the SDK and document the raw SVC as clobbering them.
2. Save and restore the full v1 FP/SIMD state around the synchronous handler.
3. Use a compiler target that forbids kernel FP/SIMD and audit every assembly exception.

## Decision outcome

Choose option 2. For SVC64, reserve a 528-byte, 16-byte-aligned assembly-owned spill below the existing 272-byte general-register frame. Save the FPCR/FPSR pair at the spill base and q0–q31 in consecutive 16-byte slots. Clear FPCR and FPSR before calling Rust, pass Rust the existing GPR frame, and restore the saved FP/SIMD state before ERET. A parked syscall retains both frames on its task's stack. Termination follows the existing non-returning scheduler contract. Other synchronous faults route to the existing panic path.

This covers synchronous FP/SIMD on v1 Cortex-A72. C3 must preserve asynchronous FP/SIMD state or enforce non-use before enabling preemptive EL0 and IRQs that can interrupt either privilege level. D8 owns hardware validation.

### Simulation

| Row | Before | Action | Afterwards | Verification |
|---:|---|---|---|---|
| 1 | SVC64 with GPR frame saved | Reserve spill, save FP state and clear handler FP control/status | Both frames live and aligned, Rust receives GPR frame | UNSAFE-2026-0029 and emitted entry sequence |
| 2 | Masked handler with both frames live | Dispatch success or typed error | Caller FP state stays on its stack and result is written to GPR slots | UNSAFE-2026-0029 and both console feature states |
| 3 | Yield or exit directive | Park or terminate the task | Yield can resume its live frames. Exit abandons them | UNSAFE-2026-0029, UNSAFE-2026-0014 and ordinary exit smoke |
| 4 | Returning SVC | Restore FP state, release spill, restore GPRs and ERET | Defined GPR result, original FP state and balanced SP | UNSAFE-2026-0029 and emitted restore sequence |

### Dependency chain

1. [T-021](../analysis/tasks/phase-b/T-021-syscall-dispatch.md) and [T-028](../analysis/tasks/phase-b/T-028-el0-userspace-wireup.md) provide synchronous dispatch and a task-owned kernel stack.
2. [T-070](../analysis/tasks/phase-b2/T-070-trap-frame-offset-assertions.md) pins the assembly/Rust frame under [ADR-0046](0046-compile-time-assembly-layout-checks.md).
3. [T-075](../analysis/tasks/phase-b2/T-075-phase-b2-closure.md) records linked binary, stack, normal QEMU and timing evidence before integration.

## Consequences

### Positive

- Returning success and rejection both preserve FP/SIMD values for direct and SDK callers.
- The Rust-visible frame and authority checks keep their existing data layout.

### Negative

- Each live SVC occupies 528 more stack bytes and performs a fixed register spill. Verify stack margin and timing before handoff.
- Additional architectural state requires an explicit contract when enabled.

### Neutral

- C3 owns asynchronous handling and D8 owns real-hardware verification.

## Pros and cons of the options

### Option 1 — Declare SDK clobbers

- **Pro:** Minimal synchronous stack use and a smaller implementation change.
- **Con:** Every caller must honor the revised contract. A separate scrub would be needed to keep handler state private.

### Option 2 — Preserve synchronous FP/SIMD (chosen)

- **Pro:** One kernel contract covers normal, diagnostic and rejection returns.
- **Con:** Fixed stack and timed-path costs. A parked syscall must retain both live frames.

### Option 3 — Restrict kernel code generation

- **Pro:** May eliminate the per-SVC cost when the restriction is transitive.
- **Con:** A wider target, dependency, boot and handwritten assembly audit. Existing kernel context paths already use FP/SIMD.

## References

- [Arm AAPCS64 SIMD and floating-point registers](https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst#simd-and-floating-point-registers).
- [Rust inline assembly ABI clobbers](https://doc.rust-lang.org/reference/inline-assembly.html#abi-clobbers).
- [ADR-0030](0030-syscall-abi.md), [ADR-0037](0037-el0-entry-context.md) and [ADR-0046](0046-compile-time-assembly-layout-checks.md).
- [Phase C C3 gate](../roadmap/phases/phase-c.md#milestone-c3--preemptive-scheduler-with-timer-tick) and [Phase D hardware scope](../roadmap/phases/phase-d.md).

## Acceptance record

- **2026-12-12:** Accepted under the maintainer's Phase B.2 delegation after proposal `053e5a8`, deliberate reread and an independent design review. T-075 retains both fresh rounds for the implementation and integration evidence.
