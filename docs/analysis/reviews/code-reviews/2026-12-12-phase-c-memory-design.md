# Code review 2026-12-12 — C5 shared translation and lifetime design

- **Change:** [ADR-0054](../../../decisions/0054-shared-translation-completion.md) for [T-084](../../tasks/phase-c/T-084-complete-cross-core-memory-protocol.md), R1 at `244334e`, corrected and verified at `19f7492`. Independent R2 from `9d6c69e` through `19f7492`, verified through `d078477`.
- **Reviewer:** memory_design_r1_code and fresh memory_design_r2_code.
- **Risk class:** Security-sensitive proposal. [Separate security review](../security-reviews/2026-12-12-phase-c-memory-design.md).

## Correctness

Require a fixed complete set including an entrant and a leaving owner on every command. R1 placed software acknowledgement inside the restricted flush methods. The capability wrappers cannot return a committed result before matching reports. A mismatch in a token alone can recover through the same full scope. Authority and report mismatches stop. R2 separated inert numeric copies from the lifetime of the live arena object and required a kernel-private capability-checked retirement operation. Both orders of entry versus closure must reach real guest tests.

## Style

The ordinary activation sequence and local minimum remain. The shared driver pays for global maintenance and a synchronization round on a board with at most four CPUs. The controlled operation has one writer and no outstanding shared guard across peer waits.

## Test coverage

The five rows cover the second-pass physical address and final access, entry and leaving races, changed data and permissions, delayed or missing confirmation, and real generation-bound frame reuse. R1 added paired disposable break controls and a same-PA write fault. A software walk or AT result cannot establish that an actual old translation was evicted. Retain the primed TTBR through the decisive access and verify the emitted instruction order.

## Documentation

Preserve the earlier SGIR exception in ADR-0051. Limit this supersession to isolated trees. Add the domain scope rider to ADR-0009, keep root binding and all ordinary local consumers and require explicit audit of the new privileged paths.

## Integration

T-084 owns implementation and matched runtime evidence. T-085 retains the phase-wide final source gates and the hardware boundary.

## Verdict

**Approve** the corrected proposal under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md). Implementation, unsafe audit and runtime evidence require their own reviews.
