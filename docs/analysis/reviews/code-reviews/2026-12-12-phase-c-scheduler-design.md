# Code review 2026-12-12 — C3 scheduling and interrupt design

- **Change:** [ADR-0052](../../../decisions/0052-pinned-preemption.md) for [T-081](../../tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md), R1 at `dfa195d`, corrections in `a579512`, `609faeb` and `ba915dd`. R2 at `ba915dd` verified through `d8a262d`.
- **Reviewer:** sched_design_r1_code and fresh sched_design_r2_code.
- **Risk class:** Security-sensitive proposal. [Separate security review](../security-reviews/2026-12-12-phase-c-scheduler-design.md).

## Correctness

R1 required a completion barrier before SEV and a second setup gate after the C1 launch. All CPUs must install run vectors and local failure handling before the first task. Fairness is bounded by fixed local slots even when intermittently runnable tasks enter the rotation. A periodic wake source survives the last exit. R2 defined the activation cutoff as the final acquire of one sticky failure word after all reports. Each owner must recheck it before its first activity, even without ERET. The pre-delivery retry and terminal object error keep the v1 ABI precedence.

## Style

Keep the four object-safe interrupt operations. The must-use token separates a line number from the complete hardware acknowledgement. Cooperative and preemptive first-entry frames are distinct and must remain independently testable.

## Test coverage

T-081 covers repeated supported interrupts, protected control registers, unexpected trap rejection, per-core setup and compiled stack budgets. T-082 adds rotation, peer overlap, mixed syscalls, cancellation, active and idle stop, and a disabled-timer negative control. Real T-067 controls must precede expanded user exposure.

## Documentation

The proposal maps five transitions and links the affected tasks and prior decisions. The acceptance change records the exact predecessor scopes in ADR-0011 and ADR-0037. Documentation and footprint checks guard the ledger and references.

## Integration

The shared IPC owner and stop IPI remain C4 work. No change to the cooperative ABI or grant of new console authority follows from acceptance.

## Verdict

**Approve** the corrected proposal under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md). Implementation, unsafe audit and runtime evidence require their own reviews.
